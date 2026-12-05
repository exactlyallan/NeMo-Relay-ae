// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Projects only status, coverage, and numeric evidence into the shared UI.
mod hardware;
mod observability;
mod overview;

use super::{
    source::SnapshotPage,
    status::RuntimeStatus,
    ui::{AMBER, Dashboard, Freshness, Panel, bold, muted},
};
use crate::{
    diagnostic_activity::Activity,
    doctor::{DoctorReport, Status},
};
use nemo_relay_types::diagnostics::{DiagnosticCount, DiagnosticMemoryPage};
use ratatui::text::Line;
use std::time::{Duration, Instant};

pub(super) struct Read<T> {
    pub at: Instant,
    pub result: Result<T, String>,
}

impl<T> Read<T> {
    fn age(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.at)
    }
}

#[derive(Default)]
pub(super) struct State {
    pub daemon: bool,
    pub cached_worker: bool,
    pub status: Option<Read<RuntimeStatus>>,
    pub activity: Option<Read<Activity>>,
    pub snapshot: Option<Read<SnapshotPage>>,
    pub memory: Option<Read<DiagnosticMemoryPage>>,
    pub doctor: Option<Read<DoctorSummary>>,
    pub checking_setup: bool,
}

pub(super) struct DoctorSummary {
    counts: [u64; 4],
}

impl From<&DoctorReport> for DoctorSummary {
    fn from(report: &DoctorReport) -> Self {
        let configuration = &report.configuration;
        let checks = configuration
            .upstream_auth
            .checks
            .iter()
            .chain(report.agents.iter().flat_map(|agent| &agent.checks))
            .chain(&report.observability)
            .chain(&report.completions)
            .map(|check| check.status);
        let mut counts = [0; 4];
        for status in [
            configuration.resolution.status,
            configuration.plugin_resolution.status,
            configuration.plugin_host_validation.status,
        ]
        .into_iter()
        .chain(checks)
        {
            let index = match status {
                Status::Pass => 0,
                Status::Warn => 1,
                Status::Fail => 2,
                Status::Info => 3,
            };
            counts[index] += 1;
        }
        Self { counts }
    }
}

fn label(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect()
}

fn count(value: DiagnosticCount) -> String {
    format!(
        "{}{}",
        value.value.get(),
        if value.saturated { "+" } else { "" }
    )
}

fn reason<T>(read: Option<&Read<T>>, pending: &str) -> String {
    read.and_then(|read| read.result.as_ref().err())
        .map_or_else(|| pending.into(), Clone::clone)
}

fn unavailable(title: &'static str, sample: Freshness, message: impl Into<String>) -> Panel {
    Panel::text(
        title,
        sample,
        vec![Line::from(bold("Unavailable", AMBER)), muted(message)],
    )
}

impl State {
    pub(super) fn dashboard(&self, target: &str, now: Instant) -> Dashboard {
        let health = self
            .status
            .as_ref()
            .and_then(|read| read.result.as_ref().ok());
        let identity = health.map_or_else(
            || "Relay listener identity unavailable".into(),
            |status| {
                format!(
                    "Relay v{} · ID {}",
                    label(&status.health.version),
                    label(&status.health.instance_id)
                )
            },
        );
        Dashboard {
            identity,
            target: target.into(),
            pages: vec![
                self.overview(now),
                self.observability(now),
                self.hardware(now),
            ],
        }
    }

    fn snapshot_sample(&self, now: Instant) -> Freshness {
        Freshness::Poll(self.snapshot.as_ref().and_then(|read| {
            read.result.as_ref().ok().map(|page| {
                let cache_age = page
                    .cache
                    .as_ref()
                    .and_then(|cache| cache.age_millis)
                    .map_or(Duration::ZERO, |age| Duration::from_millis(age.get()));
                read.age(now).saturating_add(cache_age)
            })
        }))
    }
}
