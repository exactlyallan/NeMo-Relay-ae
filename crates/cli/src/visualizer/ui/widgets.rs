// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Shared Ratatui palette and panel components.
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Cell, Paragraph, Row, Table, Widget, Wrap},
};
use std::{cmp::Reverse, time::Duration};

pub(crate) const BG: Color = Color::Rgb(0, 0, 0);
pub(crate) const FG: Color = Color::Rgb(225, 231, 224);
pub(crate) const SOFT: Color = Color::Rgb(147, 158, 150);
pub(crate) const EDGE: Color = Color::Rgb(63, 81, 67);
pub(crate) const NV_GREEN: Color = Color::Rgb(118, 185, 0);
pub(crate) const CYAN: Color = Color::Rgb(0, 187, 216);
pub(crate) const VIOLET: Color = Color::Rgb(151, 82, 246);
pub(crate) const AMBER: Color = Color::Rgb(244, 160, 0);
pub(crate) const MINT: Color = Color::Rgb(0, 201, 112);

const PLOT_CELL: &str = "⠨";
pub(crate) const CHART_HEIGHT: u16 = 7;
pub(crate) fn span(text: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(text.into(), Style::default().fg(color))
}

pub(crate) fn bold(text: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(
        text.into(),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

pub(crate) fn plain(text: impl Into<String>) -> Line<'static> {
    Line::from(span(text, FG))
}

pub(crate) fn muted(text: impl Into<String>) -> Line<'static> {
    Line::from(span(text, SOFT))
}

pub(super) fn para(lines: Vec<Line<'static>>, area: Rect, buf: &mut Buffer) {
    Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .render(area, buf);
}

pub(super) fn at(area: Rect, y: u16, height: u16) -> Rect {
    Rect::new(area.x, area.y + y, area.width, height)
}

#[derive(Clone, Copy)]
pub(crate) enum Freshness {
    Poll(Option<Duration>),
    Manual(Option<Duration>),
}

pub(super) fn panel(
    title: &str,
    sample: Freshness,
    progress: Option<f64>,
    area: Rect,
    buf: &mut Buffer,
) -> Rect {
    let elapsed = match sample {
        Freshness::Poll(age) | Freshness::Manual(age) => age,
    };
    let age = if let Some(seconds) = elapsed.map(|age| age.as_secs()) {
        if seconds < 60 {
            format!("{seconds}s ago")
        } else if seconds < 3_600 {
            format!("{}m {:02}s ago", seconds / 60, seconds % 60)
        } else {
            format!("{}h {:02}m ago", seconds / 3_600, seconds / 60 % 60)
        }
    } else {
        "—".to_owned()
    };
    let room = (area.width as usize).saturating_sub(Line::from(title).width() + age.len() + 8);
    let mut status = vec![span(" ", SOFT)];
    match (sample, progress) {
        (Freshness::Poll(_), Some(progress)) if room > 0 => {
            let width = room.min(16);
            let filled = (width as f64 * progress).floor() as usize;
            status.push(span(":".repeat(filled), NV_GREEN));
            status.push(span(".".repeat(width - filled), EDGE));
            status.push(span(" ", SOFT));
        }
        (Freshness::Poll(_), None) if room >= 6 => status.push(span("paused ", SOFT)),
        (Freshness::Manual(_), _) if room >= 6 => status.push(span("manual ", SOFT)),
        _ => {}
    }
    status.push(span(format!("{age} "), SOFT));

    let block = Block::bordered()
        .border_style(Style::default().fg(EDGE))
        .title_top(Line::from(bold(format!(" {title} "), NV_GREEN)))
        .title_top(Line::from(status).right_aligned());
    let inner = block.inner(area);
    block.render(area, buf);
    inner
}

pub(crate) struct Category {
    name: String,
    pub(crate) weight: u64,
    value: String,
    color: Color,
}

impl Category {
    pub(crate) fn new(
        name: impl Into<String>,
        weight: u64,
        value: impl Into<String>,
        color: Color,
    ) -> Self {
        Self {
            name: name.into(),
            weight,
            value: value.into(),
            color,
        }
    }

    pub(crate) fn count(name: impl Into<String>, count: u64, color: Color) -> Self {
        Self::new(name, count, count.to_string(), color)
    }
}

fn apportion(categories: &[Category], total: u128, units: usize) -> Vec<usize> {
    if total == 0 {
        return vec![0; categories.len()];
    }

    // Award leftover units to the largest remainders so both views add up to 100%.
    let mut allocations: Vec<_> = categories
        .iter()
        .enumerate()
        .map(|(index, category)| {
            let scaled = u128::from(category.weight) * units as u128;
            (index, (scaled / total) as usize, scaled % total)
        })
        .collect();
    let allocated: usize = allocations.iter().map(|&(_, count, _)| count).sum();
    allocations.sort_unstable_by_key(|&(index, _, remainder)| (Reverse(remainder), index));
    for (_, count, _) in &mut allocations[..units - allocated] {
        *count += 1;
    }
    allocations.sort_unstable_by_key(|&(index, _, _)| index);
    allocations.into_iter().map(|(_, count, _)| count).collect()
}

fn share(weight: u64, total: u128, tenths: usize) -> String {
    if total == 0 {
        return "—".into();
    }
    if weight > 0 && tenths == 0 {
        return "<0.1%".into();
    }
    if u128::from(weight) < total && tenths == 1_000 {
        return ">99.9%".into();
    }
    format!("{}.{}%", tenths / 10, tenths % 10)
}

pub(super) fn composition(
    area: Rect,
    buf: &mut Buffer,
    summary: impl Into<String>,
    unit: &str,
    categories: &[Category],
) -> Rect {
    let value_width = categories
        .iter()
        .map(|item| Line::from(item.value.as_str()).width())
        .chain([Line::from(unit).width(), 9])
        .max()
        .unwrap_or_default()
        .min(usize::from(area.width.saturating_sub(22))) as u16;
    // Reserve about one third for the plot, allowing wider exact values when needed.
    let reserved_width = (value_width + 20).max(35);
    let plot_width = area
        .width
        .div_ceil(3)
        .min(area.width.saturating_sub(reserved_width));
    let [plot, legend] = Layout::horizontal([Constraint::Length(plot_width), Constraint::Fill(1)])
        .spacing(2)
        .areas(area);
    let cells = usize::from(plot.width) * usize::from(plot.height);
    let total = categories.iter().map(|item| u128::from(item.weight)).sum();
    let dots: Vec<_> = if total == 0 {
        vec![span(PLOT_CELL, EDGE); cells]
    } else {
        // Each terminal cell holds a vertical pair of points in one color.
        categories
            .iter()
            .zip(apportion(categories, total, cells))
            .flat_map(|(item, count)| std::iter::repeat_n(span(PLOT_CELL, item.color), count))
            .collect()
    };
    let dots = dots
        .chunks(usize::from(plot.width.max(1)))
        .map(|row| Line::from(row.to_vec()))
        .collect::<Vec<_>>();
    Paragraph::new(dots).render(plot, buf);

    let summary = if total == 0 {
        "No observations".into()
    } else {
        summary.into()
    };
    Paragraph::new(Line::from(bold(summary, FG))).render(at(legend, 0, 1), buf);
    let rows = categories
        .iter()
        .zip(apportion(categories, total, 1_000))
        .map(|(item, tenths)| {
            Row::new([
                Cell::from(Line::from(vec![
                    span("▪", item.color),
                    span(format!(" {}", item.name), FG),
                ])),
                Cell::from(Line::from(span(share(item.weight, total, tenths), FG)).right_aligned()),
                Cell::from(Line::from(bold(&item.value, FG)).right_aligned()),
            ])
        });
    Table::new(
        rows,
        [
            Constraint::Min(10),
            Constraint::Length(6),
            Constraint::Length(value_width),
        ],
    )
    .header(
        Row::new([
            Cell::from("Type"),
            Cell::from(Line::from("Share").right_aligned()),
            Cell::from(Line::from(unit).right_aligned()),
        ])
        .style(Style::default().fg(SOFT)),
    )
    .column_spacing(1)
    .render(at(legend, 1, legend.height - 1), buf);

    let used = (2 + categories.len() as u16).min(legend.height);
    at(legend, used, legend.height - used)
}

pub(crate) fn shortcut(key: &str, action: &str) -> [Span<'static>; 2] {
    [bold(key, NV_GREEN), span(format!(" {action}  "), SOFT)]
}

#[cfg(test)]
#[path = "../../../tests/coverage/visualizer/widgets_tests.rs"]
mod tests;
