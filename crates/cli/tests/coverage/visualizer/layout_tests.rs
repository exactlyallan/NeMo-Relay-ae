// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

#[test]
fn scrolling_to_the_end_shows_details_and_the_end_marker() {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let now = Clock::now();
    let mut session = Session::new(now.instant);
    let rows = (0..3)
        .map(|_| {
            PanelRow::single(
                7,
                Panel::text("PANEL", Freshness::Poll(None), vec![plain("Contents")]),
            )
        })
        .collect();
    let dashboard = Dashboard {
        identity: "Relay".into(),
        target: "Gateway".into(),
        pages: vec![Page::new("OVERVIEW", rows).with_details(vec![plain("Source information")])],
    };
    session.key(KeyCode::End, now.instant, dashboard.pages.len());
    let frame = terminal
        .draw(|frame| draw(frame, &mut session, now, &dashboard))
        .unwrap();
    let screen: String = frame
        .buffer
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(screen.contains("SOURCE DETAILS"));
    assert!(screen.contains("Source information"));
    assert!(screen.ends_with(&format!(" EOF {}", "─".repeat(75))));
}

#[test]
fn chart_columns_pack_left_and_a_stacked_chart_keeps_its_chart_width() {
    let chart = |title| {
        Panel::chart(
            title,
            Freshness::Poll(None),
            "Total · 1",
            "Calls",
            [Category::count("LLM", 1, CYAN)],
        )
    };
    let rows = PanelRow::columns(CHART_HEIGHT, vec![chart("A"), chart("B"), chart("C")]);
    let height = rows[0].height(true);
    let mut board = Buffer::empty(Rect::new(0, 0, 120, height * 2));
    rows[0].draw(120, 0, true, Some(0.5), &mut board);
    rows[1].draw(120, height, true, Some(0.5), &mut board);
    assert_eq!(board[(58, 0)].symbol(), "┐");
    assert_eq!(board[(60, 0)].symbol(), "┌");
    assert_eq!(board[(118, 0)].symbol(), "┐");
    assert_eq!(board[(58, height)].symbol(), "┐");
    assert_eq!(board[(60, height)].symbol(), " ");

    let row = PanelRow::single(CHART_HEIGHT, chart("LONE CHART"));
    let mut stacked = Buffer::empty(Rect::new(0, 0, 80, height));
    row.draw(80, 0, false, Some(0.5), &mut stacked);
    assert_eq!(stacked[(STACKED_CHART_WIDTH - 1, 0)].symbol(), "┐");
    assert_eq!(stacked[(79, 0)].symbol(), " ");
}

#[test]
fn static_panels_have_a_plain_header_and_one_cell_of_inner_padding() {
    let area = Rect::new(0, 0, 59, 6);
    let mut board = Buffer::empty(area);
    Panel::text("OTHER RESOURCES", Freshness::Static, vec![plain("Info")]).draw(
        area,
        Some(0.5),
        &mut board,
    );
    let header: String = (0..area.width).map(|x| board[(x, 0)].symbol()).collect();
    assert!(header.contains("OTHER RESOURCES"));
    assert!(header.ends_with("────┐"));
    assert_eq!(board[(2, 1)].symbol(), " ");
    assert_eq!(board[(1, 2)].symbol(), " ");
    assert_eq!(board[(2, 2)].symbol(), "I");
}

#[test]
fn manual_header_and_global_shortcuts_fit_at_the_minimum_width() {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let now = Clock::now();
    let mut session = Session::new(now.instant);
    session.key(KeyCode::Char(' '), now.instant, 1);
    session.key(KeyCode::Char(' '), now.instant, 1);
    let setup = Panel::chart(
        "DOCTOR / SETUP",
        Freshness::Manual {
            key: DOCTOR_KEY,
            age: std::time::Duration::from_secs(8 * 60 + 35),
        },
        "4 local offline checks",
        "Checks",
        [Category::count("Passed", 4, MINT)],
    );
    let dashboard = Dashboard {
        identity: "Relay".into(),
        target: "Gateway".into(),
        pages: vec![Page::new("OVERVIEW", vec![PanelRow::single(9, setup)])],
    };
    let frame = terminal
        .draw(|frame| draw(frame, &mut session, now, &dashboard))
        .unwrap();
    let screen: String = frame
        .buffer
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(
        screen.contains("[tab] tabs  [↑↓] scroll  [r] refresh  [space] interval·paused  [q] quit")
    );
    assert!(screen.contains("[d] · manual 8m 35s ago"));
}

#[test]
fn refresh_strip_matches_the_panel_countdown_glyphs() {
    let mut terminal = Terminal::new(TestBackend::new(80, 1)).unwrap();
    let now = Clock::now();
    let area = Rect::new(0, 0, 80, 1);
    let frame = terminal
        .draw(|frame| draw_timer(frame, area, now, Some(0.25)))
        .unwrap();
    let width = (0..80)
        .take_while(|&x| matches!(frame.buffer[(x, 0)].symbol(), ":" | "."))
        .count() as u16;
    assert!(width > 0);
    for x in 0..width {
        if x < width / 4 {
            assert_eq!(frame.buffer[(x, 0)].symbol(), ":");
        } else {
            assert_eq!(frame.buffer[(x, 0)].symbol(), ".");
        }
    }
    let first_refresh = width / POLLS_PER_SWEEP as u16 - 1;
    assert!(first_refresh < width / 4);
    assert_eq!(frame.buffer[(first_refresh, 0)].fg, NV_GREEN);
    assert_eq!(frame.buffer[(0, 0)].fg, ELAPSED_TICK);
    assert!((width / 4..width).any(|x| frame.buffer[(x, 0)].fg == NV_GREEN));
    assert!((width / 4..width).any(|x| frame.buffer[(x, 0)].fg == EDGE));

    let frame = terminal
        .draw(|frame| draw_timer(frame, area, now, Some(0.08)))
        .unwrap();
    assert_eq!(frame.buffer[(first_refresh, 0)].symbol(), ".");
    assert_eq!(frame.buffer[(first_refresh, 0)].fg, NV_GREEN);

    let frame = terminal
        .draw(|frame| draw_timer(frame, area, now, Some(0.0)))
        .unwrap();
    for x in 0..width {
        assert_eq!(frame.buffer[(x, 0)].symbol(), ".");
        assert_eq!(frame.buffer[(x, 0)].fg, EDGE);
    }
    let clock: String = (width..80).map(|x| frame.buffer[(x, 0)].symbol()).collect();
    assert!(clock.starts_with(" Now "));
    assert!(clock.ends_with(" UTC "));
}
