// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Source-independent pages, rendering, and interaction for the fixture and live viewer.
mod session;
mod widgets;

#[cfg(test)]
#[path = "../../../tests/coverage/visualizer/layout_tests.rs"]
mod tests;

pub(crate) use session::{Action, Clock, DOCTOR_KEY, Session};
pub(crate) use widgets::{
    AMBER, CHART_HEIGHT, CYAN, Category, EDGE, FG, Freshness, MINT, SOFT, VIOLET, bold,
    format_elapsed, muted, plain, shortcut, span,
};

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::Line,
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};
use session::POLLS_PER_SWEEP;
use widgets::{
    BG, NV_GREEN, PANEL_PADDING, TIMER_ELAPSED, TIMER_PENDING, at, composition, panel, para,
};

const INACTIVE_TAB: Color = Color::Rgb(56, 86, 7);
const ELAPSED_TICK: Color = Color::Rgb(92, 112, 93);
const TWO_COLUMN_MIN: u16 = 100;
// A 120-column terminal's chart column, used for readable stacked charts.
const STACKED_CHART_WIDTH: u16 = 59;
const DETAILS_HEIGHT: u16 = 4 + 2 * PANEL_PADDING;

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

    pub(crate) fn with_details(mut self, lines: Vec<Line<'static>>) -> Self {
        self.details = Some(Panel::text("SOURCE DETAILS", Freshness::Static, lines));
        self
    }
}

pub(crate) struct PanelRow {
    height: u16,
    left: Panel,
    layout: RowLayout,
}

enum RowLayout {
    Full,
    Columns(Option<Panel>),
}

impl PanelRow {
    pub(crate) fn single(height: u16, panel: Panel) -> Self {
        let layout = if panel.is_chart() {
            RowLayout::Columns(None)
        } else {
            RowLayout::Full
        };
        Self {
            height: height + 2 * PANEL_PADDING,
            left: panel,
            layout,
        }
    }

    pub(crate) fn pair(height: u16, left: Panel, right: Panel) -> Self {
        Self {
            height: height + 2 * PANEL_PADDING,
            left,
            layout: RowLayout::Columns(Some(right)),
        }
    }

    pub(crate) fn columns(height: u16, panels: Vec<Panel>) -> Vec<Self> {
        let mut panels = panels.into_iter();
        std::iter::from_fn(|| {
            Some(Self {
                height: height + 2 * PANEL_PADDING,
                left: panels.next()?,
                layout: RowLayout::Columns(panels.next()),
            })
        })
        .collect()
    }

    fn height(&self, wide: bool) -> u16 {
        if matches!(self.layout, RowLayout::Columns(Some(_))) && !wide {
            2 * self.height + 1
        } else {
            self.height
        }
    }

    fn draw(&self, width: u16, y: u16, wide: bool, progress: Option<f64>, buf: &mut Buffer) {
        let area = Rect::new(0, y, width, self.height);
        match &self.layout {
            RowLayout::Full => self.left.draw(area, progress, buf),
            RowLayout::Columns(right) if wide => {
                let column = width.saturating_sub(1) / 2;
                self.left
                    .draw(Rect::new(0, y, column, self.height), progress, buf);
                if let Some(right) = right {
                    right.draw(Rect::new(column + 1, y, column, self.height), progress, buf);
                }
            }
            RowLayout::Columns(right) => {
                self.left.draw_stacked(area, progress, buf);
                if let Some(right) = right {
                    right.draw_stacked(at(area, self.height + 1, self.height), progress, buf);
                }
            }
        }
    }
}

enum Content {
    Text(Vec<Line<'static>>),
    Chart {
        summary: String,
        unit: &'static str,
        categories: Vec<Category>,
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
            },
        }
    }

    fn is_chart(&self) -> bool {
        matches!(self.content, Content::Chart { .. })
    }

    fn draw_stacked(&self, mut area: Rect, progress: Option<f64>, buf: &mut Buffer) {
        if self.is_chart() {
            area.width = area.width.min(STACKED_CHART_WIDTH);
        }
        self.draw(area, progress, buf);
    }

    fn draw(&self, area: Rect, progress: Option<f64>, buf: &mut Buffer) {
        let inner = panel(self.title, self.freshness, progress, area, buf);
        match &self.content {
            Content::Text(lines) => para(lines.clone(), inner, buf),
            Content::Chart {
                summary,
                unit,
                categories,
            } => composition(inner, buf, summary, unit, categories),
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
            let reached = column < elapsed;
            let mark = if reached {
                TIMER_ELAPSED
            } else {
                TIMER_PENDING
            };
            let color = if elapsed > 0 && boundaries.clone().any(|boundary| boundary == column) {
                NV_GREEN
            } else if reached {
                ELAPSED_TICK
            } else {
                EDGE
            };
            span(mark, color)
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

    let rate = format!("interval·{}", session.rate_label());
    let shortcuts = [
        ("tab", "tabs"),
        ("↑↓", "scroll"),
        ("r", "refresh"),
        ("space", rate.as_str()),
        ("q", "quit"),
    ];
    frame.render_widget(
        Paragraph::new(Line::from(
            std::iter::once(span(" ", SOFT))
                .chain(
                    shortcuts
                        .into_iter()
                        .flat_map(|(key, action)| shortcut(key, action)),
                )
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
    let wide = viewport.width >= TWO_COLUMN_MIN;
    let content_height = page
        .rows
        .iter()
        .map(|row| row.height(wide) + 1)
        .sum::<u16>()
        .saturating_sub(1);
    let details = page.details.as_ref();
    let total = content_height
        + if details.is_some() {
            1 + DETAILS_HEIGHT
        } else {
            0
        }
        + 2;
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
    let end = total - 1;
    board.set_string(0, end, " EOF ", Style::default().fg(SOFT));
    Block::new()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(EDGE))
        .render(
            Rect::new(5, end, viewport.width.saturating_sub(5), 1),
            &mut board,
        );
    for y in 0..viewport.height.min(total - session.scroll) {
        for x in 0..viewport.width {
            frame.buffer_mut()[(x, viewport.y + y)] = board[(x, y + session.scroll)].clone();
        }
    }
}
