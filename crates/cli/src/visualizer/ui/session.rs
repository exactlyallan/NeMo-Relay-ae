// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

use crossterm::event::KeyCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(super) const POLLS_PER_SWEEP: usize = 6;
const CADENCES: [Option<u64>; 4] = [Some(1), Some(5), Some(20), None];

#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub(crate) instant: Instant,
    pub(crate) utc_seconds: u64,
}

impl Clock {
    pub(crate) fn now() -> Self {
        Self {
            instant: Instant::now(),
            utc_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        }
    }

    pub(super) fn utc(self) -> String {
        let seconds = self.utc_seconds % 86_400;
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Action {
    None,
    Refresh,
    Setup,
    Quit,
}

pub(crate) struct Session {
    pub(crate) page: usize,
    pub(crate) scroll: u16,
    pub(crate) details: bool,
    cadence: usize,
    next_poll: Option<Instant>,
    completed_polls: usize,
    pub(super) viewport: u16,
}

impl Session {
    pub(crate) fn new(now: Instant) -> Self {
        let mut session = Self {
            page: 0,
            scroll: 0,
            details: false,
            cadence: 1,
            next_poll: None,
            completed_polls: 0,
            viewport: 1,
        };
        session.schedule(now);
        session
    }

    fn schedule(&mut self, now: Instant) {
        self.next_poll = CADENCES[self.cadence].map(|seconds| now + Duration::from_secs(seconds));
    }

    pub(super) fn rate_label(&self) -> &'static str {
        ["1s", "5s", "20s", "paused"][self.cadence]
    }

    pub(crate) fn due(&mut self, now: Instant) -> bool {
        if self.next_poll.is_some_and(|deadline| now >= deadline) {
            self.completed_polls = (self.completed_polls + 1) % POLLS_PER_SWEEP;
            self.schedule(now);
            return true;
        }
        false
    }

    pub(super) fn poll_progress(&self, now: Instant) -> Option<f64> {
        let remaining = self.next_poll?.saturating_duration_since(now);
        Some((1.0 - remaining.as_secs_f64() / CADENCES[self.cadence]? as f64).clamp(0.0, 1.0))
    }

    pub(super) fn sweep_progress(&self, now: Instant) -> Option<f64> {
        let progress = self.poll_progress(now)?;
        Some((self.completed_polls as f64 + progress) / POLLS_PER_SWEEP as f64)
    }

    pub(crate) fn key(&mut self, code: KeyCode, now: Instant, pages: usize) -> Action {
        let pages = pages.max(1);
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return Action::Quit,
            KeyCode::Char('r') => {
                self.completed_polls = 0;
                self.schedule(now);
                return Action::Refresh;
            }
            KeyCode::Char('s') => {
                self.select(0);
                return Action::Setup;
            }
            KeyCode::Char(' ') => {
                self.cadence = (self.cadence + 1) % CADENCES.len();
                self.completed_polls = 0;
                self.schedule(now);
            }
            KeyCode::Char(c @ '1'..='9') if (c as usize - '1' as usize) < pages => {
                self.select(c as usize - '1' as usize);
            }
            KeyCode::Tab | KeyCode::Right => self.select((self.page + 1) % pages),
            KeyCode::BackTab | KeyCode::Left => self.select((self.page + pages - 1) % pages),
            KeyCode::Char('d') => self.details = !self.details,
            KeyCode::Down | KeyCode::Char('j') => self.scroll = self.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(self.viewport),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(self.viewport),
            KeyCode::Home => self.scroll = 0,
            KeyCode::End => self.scroll = u16::MAX,
            _ => {}
        }
        Action::None
    }

    fn select(&mut self, page: usize) {
        self.page = page;
        self.scroll = 0;
    }
}

#[cfg(test)]
#[path = "../../../tests/coverage/visualizer/session_tests.rs"]
mod tests;
