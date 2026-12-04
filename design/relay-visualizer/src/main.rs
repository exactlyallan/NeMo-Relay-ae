// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Throwaway design fixture. No Relay connection, probes, payloads, or live collection.
#[path = "../../../crates/cli/src/visualizer/ui/mod.rs"]
mod ui;
mod views;

use ui::{Action, Clock, Session};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    style::{Color, Modifier},
};
use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

// The fixture uses the same session and renderer as the live viewer.
struct Fixture {
    sample: usize,
    sampled_at: Instant,
    setup_at: Instant,
    setup_runs: u64,
    tool_started_at: Option<Instant>,
    started: Instant,
}

impl Fixture {
    fn new(now: Instant) -> Self {
        Self {
            sample: 0,
            sampled_at: now,
            setup_at: now,
            setup_runs: 1,
            tool_started_at: None,
            started: now,
        }
    }

    fn refresh(&mut self, now: Instant) {
        self.sampled_at = now;
        self.sample = (self.sample + 1).min(2);
        if self.sample == 2 && self.tool_started_at.is_none() {
            self.tool_started_at = Some(now);
        }
    }

    fn hardware_age(&self, now: Instant) -> Duration {
        let source_elapsed = self.sampled_at.duration_since(self.started) + Duration::from_secs(2);
        let age_at_read =
            Duration::new(source_elapsed.as_secs() % 5, source_elapsed.subsec_nanos());
        age_at_read + now.saturating_duration_since(self.sampled_at)
    }

    fn tool_elapsed(&self) -> String {
        format!(
            "{:.1}s elapsed",
            0.7 + self
                .sampled_at
                .saturating_duration_since(self.tool_started_at.unwrap_or(self.sampled_at))
                .as_secs_f64()
        )
    }
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

fn rgb(color: Color, fallback: [u8; 3]) -> [u8; 3] {
    match color {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Black => [0, 0, 0],
        Color::White => [255, 255, 255],
        _ => fallback,
    }
}
/// Export the actual Ratatui cell buffer, never a browser recreation of the layout.
fn export(buffer: &Buffer, destination: &Path) -> io::Result<()> {
    let mut text = String::new();
    let mut cells = Vec::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            let c = &buffer[(x, y)];
            text.push_str(c.symbol());
            cells.push(serde_json::json!([
                c.symbol(),
                rgb(c.fg, [225, 231, 224]),
                rgb(c.bg, [0, 0, 0]),
                c.modifier.contains(Modifier::BOLD),
                c.modifier.contains(Modifier::DIM),
                c.modifier.contains(Modifier::REVERSED)
            ]));
        }
        text.push('\n');
    }
    let data = serde_json::json!({"width":buffer.area.width,"height":buffer.area.height,"cells":cells,"renderer":"ratatui 0.30.2 / TestBackend"});
    fs::write(destination.with_extension("txt"), text)?;
    fs::write(
        destination.with_extension("json"),
        serde_json::to_vec(&data)?,
    )
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--export") {
        let destination = args
            .get(2)
            .expect("--export requires a destination directory");
        fs::create_dir_all(destination)?;
        let sampled = Instant::now();
        let preview = Clock {
            instant: sampled + Duration::from_secs(3),
            utc_seconds: 14 * 3600 + 32 * 60 + 53,
        };
        for (width, height) in [(120, 44), (120, 32), (100, 40), (80, 32)] {
            for page in 0..3 {
                let mut session = Session::new(sampled);
                session.page = page;
                let dashboard = views::dashboard(&Fixture::new(sampled), preview.instant);
                let mut terminal = Terminal::new(TestBackend::new(width, height))
                    .expect("TestBackend is infallible");
                terminal
                    .draw(|f| ui::draw(f, &mut session, preview, &dashboard))
                    .expect("TestBackend is infallible");
                let name = ["overview", "observability", "hardware"][page];
                export(
                    terminal.backend().buffer(),
                    &Path::new(destination).join(format!("{name}-{width}x{height}")),
                )?;
            }
        }
        return Ok(());
    }
    let started = Instant::now();
    let mut fixture = Fixture::new(started);
    let mut session = Session::new(started);
    let _restore = Restore;
    let mut terminal = ratatui::try_init()?;
    loop {
        let now = Clock::now();
        if session.due(now.instant) {
            fixture.refresh(now.instant);
        }
        let dashboard = views::dashboard(&fixture, now.instant);
        terminal.draw(|f| ui::draw(f, &mut session, now, &dashboard))?;
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
        {
            if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                break;
            }
            let now = Instant::now();
            match session.key(key.code, now, dashboard.pages.len()) {
                Action::Quit => break,
                Action::Refresh => fixture.refresh(now),
                Action::Setup => {
                    fixture.setup_at = now;
                    fixture.setup_runs += 1;
                }
                Action::None => {}
            }
        }
    }
    Ok(())
}
