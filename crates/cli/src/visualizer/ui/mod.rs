// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Source-independent pages, rendering, and interaction for the fixture and live viewer.
mod session;
mod widgets;

pub(crate) use session::{Action, Clock, Session};
pub(crate) use widgets::{
    AMBER, CHART_HEIGHT, CYAN, Category, EDGE, FG, Freshness, MINT, SOFT, VIOLET, bold, muted,
    plain, shortcut, span,
};

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, Paragraph},
};
use session::POLLS_PER_SWEEP;
use widgets::{BG, NV_GREEN, at, composition, panel, para};

const INACTIVE_TAB: Color = Color::Rgb(56, 86, 7);
const ELAPSED_TICK: Color = Color::Rgb(92, 112, 93);
const SINGLE_TICK: &str = "⠄";
const STACKED_TICK: &str = "⠆";
const DETAILS_HEIGHT: u16 = 4;

pub(crate) struct Dashboard {
    pub(crate) identity: String,
    pub(crate) target: String,
    pub(crate) pages: Vec<Page>,
}

pub(crate) struct Page {
    pub(crate) title: &'static str,
    rows: Vec<PanelRow>,
    details: Option<Panel>,
}

impl Page {
    pub(crate) fn new(title: &'static str, rows: Vec<PanelRow>) -> Self {
        Self {
            title,
            rows,
            details: None,
        }
    }

    pub(crate) fn with_details(mut self, sample: Freshness, lines: Vec<Line<'static>>) -> Self {
        self.details = Some(Panel::text("SOURCE DETAILS", sample, lines));
        self
    }
}

pub(crate) struct PanelRow {
    height: u16,
    left: Panel,
    right: Option<Panel>,
}

impl PanelRow {
    pub(crate) fn single(height: u16, panel: Panel) -> Self {
        Self {
            height,
            left: panel,
            right: None,
        }
    }

    pub(crate) fn pair(height: u16, left: Panel, right: Panel) -> Self {
        Self {
            height,
            left,
            right: Some(right),
        }
    }

    fn height(&self, wide: bool) -> u16 {
        if self.right.is_some() && !wide {
            2 * self.height + 1
        } else {
            self.height
        }
    }

    fn draw(&self, width: u16, y: u16, wide: bool, progress: Option<f64>, buf: &mut Buffer) {
        let area = Rect::new(0, y, width, self.height);
        match &self.right {
            Some(right) if wide => {
                let [left_area, right_area] = Layout::horizontal([Constraint::Ratio(1, 2); 2])
                    .spacing(1)
                    .areas(area);
                self.left.draw(left_area, progress, buf);
                right.draw(right_area, progress, buf);
            }
            Some(right) => {
                self.left.draw(area, progress, buf);
                right.draw(at(area, self.height + 1, self.height), progress, buf);
            }
            None => self.left.draw(area, progress, buf),
        }
    }
}

enum Content {
    Text(Vec<Line<'static>>),
    Chart {
        summary: String,
        unit: &'static str,
        categories: Vec<Category>,
        notes: Vec<Line<'static>>,
    },
}

pub(crate) struct Panel {
    title: &'static str,
    freshness: Freshness,
    content: Content,
}

impl Panel {
    pub(crate) fn text(
        title: &'static str,
        freshness: Freshness,
        lines: Vec<Line<'static>>,
    ) -> Self {
        Self {
            title,
            freshness,
            content: Content::Text(lines),
        }
    }

    pub(crate) fn chart(
        title: &'static str,
        freshness: Freshness,
        summary: impl Into<String>,
        unit: &'static str,
        categories: impl Into<Vec<Category>>,
    ) -> Self {
        Self {
            title,
            freshness,
            content: Content::Chart {
                summary: summary.into(),
                unit,
                categories: categories.into(),
                notes: Vec::new(),
            },
        }
    }

    pub(crate) fn with_notes(mut self, lines: Vec<Line<'static>>) -> Self {
        match &mut self.content {
            Content::Text(existing) => existing.extend(lines),
            Content::Chart { notes, .. } => notes.extend(lines),
        }
        self
    }

    fn draw(&self, area: Rect, progress: Option<f64>, buf: &mut Buffer) {
        let inner = panel(self.title, self.freshness, progress, area, buf);
        match &self.content {
            Content::Text(lines) => para(lines.clone(), inner, buf),
            Content::Chart {
                summary,
                unit,
                categories,
                notes,
            } => {
                let remaining = composition(inner, buf, summary, unit, categories);
                para(notes.clone(), remaining, buf);
            }
        }
    }
}

fn draw_tabs(frame: &mut Frame<'_>, area: Rect, selected: usize, pages: &[Page]) {
    let width =
        |page: &Page| (Line::from(page.title).width() + 6).min(usize::from(area.width)) as u16;
    let mut visible_width: usize = pages[..=selected]
        .iter()
        .map(|page| usize::from(width(page)))
        .sum();
    let mut first = 0;
    while visible_width > usize::from(area.width) {
        visible_width -= usize::from(width(&pages[first]));
        first += 1;
    }

    let mut x = area.x;
    for (index, page) in pages.iter().enumerate().skip(first) {
        let width = width(page);
        if width > area.right() - x {
            break;
        }
        let background = if selected == index {
            NV_GREEN
        } else {
            INACTIVE_TAB
        };
        frame.render_widget(
            Paragraph::new(Line::from(span(page.title, BG)))
                .centered()
                .style(Style::default().bg(background)),
            Rect::new(x, area.y, width, 1),
        );
        x += width;
    }
}

fn draw_timer(frame: &mut Frame<'_>, area: Rect, now: Clock, progress: Option<f64>) {
    let clock = Line::from(vec![
        span("Now ", SOFT),
        span(now.utc(), FG),
        span(" UTC ", SOFT),
    ]);
    let [strip, time] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(clock.width() as u16),
    ])
    .spacing(1)
    .areas(area);
    let width = usize::from(strip.width);
    let elapsed = (progress.unwrap_or(0.0) * width as f64).floor() as usize;
    let boundaries = (1..=POLLS_PER_SWEEP).map(|poll| poll * width / POLLS_PER_SWEEP - 1);
    let ticks = (0..width)
        .map(|column| {
            if column < elapsed {
                span(STACKED_TICK, ELAPSED_TICK)
            } else if elapsed > 0 && boundaries.clone().any(|boundary| boundary == column) {
                span(SINGLE_TICK, NV_GREEN)
            } else {
                span(SINGLE_TICK, EDGE)
            }
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(Line::from(ticks)), strip);
    frame.render_widget(Paragraph::new(clock), time);
}

pub(crate) fn draw(
    frame: &mut Frame<'_>,
    session: &mut Session,
    now: Clock,
    dashboard: &Dashboard,
) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().fg(FG).bg(BG)), area);
    if area.width < 80 || area.height < 24 {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(bold("NEMO RELAY VIZ", NV_GREEN)),
                plain("Resize to at least 80 × 24."),
                Line::from(Vec::from(shortcut("q", "quit"))),
            ]),
            area,
        );
        return;
    }
    session.page = session.page.min(dashboard.pages.len().saturating_sub(1));
    let Some(page) = dashboard.pages.get(session.page) else {
        return;
    };

    let identity = &dashboard.identity;
    let target = &dashboard.target;
    let full_header = identity.chars().count() + 4 + target.chars().count() <= area.width as usize;
    let shortcuts_y = if full_header { 2 } else { 3 };
    let tabs_y = shortcuts_y + 2;
    let content_rule_y = tabs_y + 1;
    frame.render_widget(
        Paragraph::new(Line::from(bold(" NEMO RELAY VIZ", NV_GREEN))),
        at(area, 0, 1),
    );
    if full_header {
        frame.render_widget(
            Paragraph::new(muted(format!(" {identity} · {target}"))),
            at(area, 1, 1),
        );
    } else {
        frame.render_widget(
            Paragraph::new(muted(format!(" {identity}"))),
            at(area, 1, 1),
        );
        frame.render_widget(Paragraph::new(muted(format!(" {target}"))), at(area, 2, 1));
    }

    let rate = format!("interval [{}]", session.rate_label());
    let shortcuts = [
        (" Tab", "tabs"),
        ("↑↓", "scroll"),
        ("r", "refresh"),
        ("Space", rate.as_str()),
        ("d", "details"),
        ("q", "quit"),
    ];
    frame.render_widget(
        Paragraph::new(Line::from(
            shortcuts
                .into_iter()
                .flat_map(|(key, action)| shortcut(key, action))
                .collect::<Vec<_>>(),
        )),
        at(area, shortcuts_y, 1),
    );
    draw_tabs(frame, at(area, tabs_y, 1), session.page, &dashboard.pages);
    frame.render_widget(
        Block::new()
            .borders(Borders::TOP)
            .border_type(BorderType::Thick)
            .border_style(Style::default().fg(EDGE)),
        at(area, content_rule_y, 1),
    );
    draw_timer(
        frame,
        at(area, content_rule_y + 1, 1),
        now,
        session.sweep_progress(now.instant),
    );

    let viewport_top = content_rule_y + 3;
    let viewport = at(area, viewport_top, area.height - viewport_top);
    session.viewport = viewport.height;
    let wide = viewport.width >= 100;
    let content_height = page
        .rows
        .iter()
        .map(|row| row.height(wide) + 1)
        .sum::<u16>()
        .saturating_sub(1);
    let details = page.details.as_ref().filter(|_| session.details);
    let total = content_height
        + if details.is_some() {
            1 + DETAILS_HEIGHT
        } else {
            0
        };
    session.scroll = session.scroll.min(total.saturating_sub(viewport.height));

    let mut board = Buffer::empty(Rect::new(0, 0, viewport.width, total));
    board.set_style(board.area, Style::default().fg(FG).bg(BG));
    let progress = session.poll_progress(now.instant);
    let mut y = 0;
    for row in &page.rows {
        row.draw(viewport.width, y, wide, progress, &mut board);
        y += row.height(wide) + 1;
    }
    if let Some(panel) = details {
        panel.draw(
            Rect::new(0, y, viewport.width, DETAILS_HEIGHT),
            progress,
            &mut board,
        );
    }
    for y in 0..viewport.height.min(total - session.scroll) {
        for x in 0..viewport.width {
            frame.buffer_mut()[(x, viewport.y + y)] = board[(x, y + session.scroll)].clone();
        }
    }
}
