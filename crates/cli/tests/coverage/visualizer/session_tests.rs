// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn timer_wraps_after_six_polls_and_manual_refresh_restarts_the_cadence() {
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    let mut session = Session::new(start);
    assert!(!session.due(at(4)));
    assert_eq!(session.poll_progress(at(3)), Some(0.6));
    for poll in 1..POLLS_PER_SWEEP {
        let now = at(poll as u64 * 5);
        assert!(session.due(now));
        assert_eq!(session.sweep_progress(now), Some(poll as f64 / 6.0));
    }
    assert!(session.due(at(30)));
    assert_eq!(session.sweep_progress(at(30)), Some(0.0));
    assert_eq!(session.key(KeyCode::Char('r'), at(33), 3), Action::Refresh);
    assert!(!session.due(at(35)));
    assert!(session.due(at(38)));
    session.key(KeyCode::Char(' '), at(39), 3);
    session.key(KeyCode::Char(' '), at(40), 3);
    assert_eq!(session.sweep_progress(at(41)), None);
    assert!(!session.due(at(60)));
}

#[test]
fn navigation_reaches_a_registered_page_beyond_the_original_three() {
    let now = Instant::now();
    let mut session = Session::new(now);
    session.key(KeyCode::Left, now, 4);
    assert_eq!(session.page, 3);
    session.key(KeyCode::Tab, now, 4);
    assert_eq!(session.page, 0);
    session.key(KeyCode::Char('4'), now, 4);
    assert_eq!(session.page, 3);
}

#[test]
fn doctor_key_returns_to_the_overview() {
    let now = Instant::now();
    let mut session = Session::new(now);
    session.key(KeyCode::Tab, now, 3);
    assert_eq!(session.key(KeyCode::Char('s'), now, 3), Action::None);
    assert_eq!(session.page, 1);
    assert_eq!(session.key(KeyCode::Char('d'), now, 3), Action::Setup);
    assert_eq!(session.page, 0);
}
