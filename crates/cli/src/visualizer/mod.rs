// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Read-only terminal attachment for an existing local Relay listener.
mod model;
mod source;
mod status;
mod ui;

use self::{
    model::{DoctorSummary, Read, State},
    source::{SnapshotPage, Target},
    status::RuntimeStatus,
    ui::{Action, Clock, Session},
};
use crate::{
    diagnostic_activity::Activity,
    doctor::{DoctorProbeMode, collect_report},
    error::CliError,
    gateway::client::{loopback_authority, parse_loopback_url},
    server::GatewayOverrides,
};
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use futures_util::StreamExt;
use nemo_relay_types::diagnostics::DiagnosticMemoryPage;
use std::{
    io::{self, IsTerminal},
    process::ExitCode,
    sync::mpsc,
    time::{Duration, Instant},
};
use tokio::{sync::mpsc as async_mpsc, task::JoinSet};
use uuid::Uuid;

struct RestoreTerminal;

impl Drop for RestoreTerminal {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

enum Update {
    Status(Read<RuntimeStatus>),
    Activity(Read<Activity>),
    Snapshot(Box<Read<SnapshotPage>>),
    Memory(Box<Read<DiagnosticMemoryPage>>),
}

struct Poller {
    requests: mpsc::SyncSender<()>,
    busy: bool,
}

impl Poller {
    fn start(
        name: &str,
        output: async_mpsc::Sender<Update>,
        read: impl Fn(&async_mpsc::Sender<Update>) -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let (requests, work) = mpsc::sync_channel(1);
        // A blocked socket read can finish independently of terminal/runtime teardown.
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || while work.recv().is_ok() && read(&output) {})?;
        Ok(Self {
            requests,
            busy: false,
        })
    }

    fn request(&mut self) {
        if !self.busy && self.requests.try_send(()).is_ok() {
            self.busy = true;
        }
    }
}

pub(crate) async fn run(
    url: String,
    daemon: bool,
    worker: Option<Uuid>,
    max_bytes: usize,
    overrides: GatewayOverrides,
) -> Result<ExitCode, CliError> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(CliError::Config(
            "--viewer requires an interactive terminal. Omit --viewer for JSON inspection.".into(),
        ));
    }
    let (host, port) = parse_loopback_url(&url).map_err(CliError::Config)?;
    let authority = loopback_authority(&host, port);
    let target_label = match worker {
        Some(id) => format!("worker {id} · {authority}"),
        None if daemon => format!("local daemon · {authority}"),
        None => format!("local gateway · {authority}"),
    };
    let target = Target {
        url,
        daemon,
        worker,
        max_bytes,
    };
    let status_target = target.clone();
    let (sender, mut updates) = async_mpsc::channel(4);
    let mut public = Poller::start("relay-viz-status", sender.clone(), move |output| {
        let result = status::read(
            &status_target.url,
            status_target.daemon,
            status_target.worker,
        )
        .map_err(str::to_owned);
        output
            .blocking_send(Update::Status(Read {
                at: Instant::now(),
                result,
            }))
            .is_ok()
    })?;
    let mut diagnostics = Poller::start("relay-viz-diagnostics", sender, move |output| {
        // Serialize private reads so a single viewer can use a one-slot read budget.
        let result = target.activity();
        if output
            .blocking_send(Update::Activity(Read {
                at: Instant::now(),
                result,
            }))
            .is_err()
        {
            return false;
        }
        let result = target.snapshot();
        if output
            .blocking_send(Update::Snapshot(Box::new(Read {
                at: Instant::now(),
                result,
            })))
            .is_err()
        {
            return false;
        }
        let result = target.memory();
        output
            .blocking_send(Update::Memory(Box::new(Read {
                at: Instant::now(),
                result,
            })))
            .is_ok()
    })?;

    let mut state = State {
        daemon,
        cached_worker: worker.is_some(),
        ..State::default()
    };
    let mut session = Session::new(Instant::now());
    let mut doctor = JoinSet::new();
    let _restore = RestoreTerminal;
    let mut terminal = ratatui::try_init()?;
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let terminate = termination_signal();
    tokio::pin!(terminate);

    public.request();
    diagnostics.request();
    loop {
        let now = Clock::now();
        if session.due(now.instant) {
            public.request();
            diagnostics.request();
        }
        let dashboard = state.dashboard(&target_label, now.instant);
        terminal.draw(|frame| ui::draw(frame, &mut session, now, &dashboard))?;

        tokio::select! {
            _ = &mut interrupt => break,
            _ = &mut terminate => break,
            _ = tick.tick() => {}
            Some(update) = updates.recv() => match update {
                Update::Status(read) => {
                    public.busy = false;
                    state.status = Some(read);
                }
                Update::Snapshot(read) => state.snapshot = Some(*read),
                Update::Activity(read) => state.activity = Some(read),
                Update::Memory(read) => {
                    diagnostics.busy = false;
                    state.memory = Some(*read);
                }
            },
            result = doctor.join_next(), if !doctor.is_empty() => {
                state.checking_setup = false;
                state.doctor = Some(match result {
                    Some(Ok(report)) => report,
                    _ => Read { at: Instant::now(), result: Err("Offline Doctor did not complete".into()) },
                });
            }
            event = events.next() => {
                let Some(event) = event else { break; };
                if let Event::Key(key) = event? && key.kind != KeyEventKind::Release {
                    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                        break;
                    }
                    match session.key(key.code, Instant::now(), dashboard.pages.len()) {
                        Action::Quit => break,
                        Action::Refresh => {
                            public.request();
                            diagnostics.request();
                        }
                        Action::Setup if doctor.is_empty() => {
                            state.checking_setup = true;
                            let overrides = overrides.clone();
                            doctor.spawn(async move {
                                let result = collect_report(None, DoctorProbeMode::Offline, &overrides)
                                    .await.map(|report| DoctorSummary::from(&report))
                                    .map_err(|_| "Offline Doctor report unavailable".into());
                                Read { at: Instant::now(), result }
                            });
                        }
                        Action::Setup | Action::None => {}
                    }
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

async fn termination_signal() {
    #[cfg(unix)]
    if let Ok(mut signal) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        signal.recv().await;
        return;
    }
    std::future::pending::<()>().await;
}
