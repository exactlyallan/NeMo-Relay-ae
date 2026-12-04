// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Source lifetime diagnostic outcomes and retention coverage.
use super::{
    super::ui::{
        AMBER, CHART_HEIGHT, Category, EDGE, Freshness, MINT, Page, Panel, PanelRow, bold, muted,
        plain,
    },
    State, count, label, reason, unavailable,
};
use nemo_relay_types::diagnostics::DiagnosticTotals;
use ratatui::text::Line;
use std::time::Instant;

impl State {
    pub(super) fn observability(&self, now: Instant) -> Page {
        let sample = self.snapshot_sample(now);
        let telemetry = Panel::text(
            "PLUGIN TELEMETRY",
            Freshness::Poll(None),
            vec![
                Line::from(bold("Unavailable from this read surface", AMBER)),
                muted(
                    "LLM and tool totals, tokens, prices, latency, and delivery need a plugin telemetry source.",
                ),
            ],
        );
        let Some(page) = self
            .snapshot
            .as_ref()
            .and_then(|read| read.result.as_ref().ok())
        else {
            return Page::new(
                "OBSERVABILITY PLUGIN",
                vec![
                    PanelRow::single(
                        6,
                        unavailable(
                            "DIAGNOSTIC OUTCOMES",
                            sample,
                            reason(self.snapshot.as_ref(), "Waiting for an authorized snapshot"),
                        ),
                    ),
                    PanelRow::single(6, telemetry),
                ],
            );
        };

        let snapshot = &page.snapshot;
        let totals = snapshot.lifetime.totals;
        let evidence = Panel::text(
            "READ COVERAGE",
            sample,
            vec![
                plain(format!(
                    "{} recording calls over source lifetime",
                    count(totals.recorded_events_total)
                )),
                plain(format!(
                    "{} component rows · {} retained events",
                    snapshot.components.len(),
                    snapshot.events.len()
                )),
                plain(format!(
                    "{} events evicted · {} omitted",
                    count(snapshot.coverage.loss.events_evicted),
                    count(snapshot.coverage.loss.events_omitted)
                )),
                muted(
                    if snapshot.continuation.is_some()
                        || snapshot.coverage.retention.query_truncated
                    {
                        "Partial page"
                    } else {
                        "Returned page"
                    },
                ),
            ],
        );
        Page::new(
            "OBSERVABILITY PLUGIN",
            vec![
                PanelRow::pair(CHART_HEIGHT, outcomes(totals, sample), evidence),
                PanelRow::single(6, telemetry),
            ],
        )
        .with_details(
            sample,
            vec![
                plain(format!(
                    "Source · {} · {}",
                    label(&snapshot.source.process_role),
                    snapshot.source.instance_id
                )),
                muted("Shares cover diagnostic occurrences over the source lifetime."),
            ],
        )
    }
}

fn outcomes(totals: DiagnosticTotals, sample: Freshness) -> Panel {
    let parts = [
        totals.successes_total,
        totals.failures_total,
        totals.unspecified_total,
    ];
    let sum: u128 = parts.iter().map(|part| u128::from(part.value.get())).sum();
    let total = totals.occurrences_total;
    if total.saturated
        || parts.iter().any(|part| part.saturated)
        || sum != u128::from(total.value.get())
    {
        return Panel::text(
            "DIAGNOSTIC OUTCOMES",
            sample,
            vec![
                plain(format!("{} lifetime occurrences", count(total))),
                plain(format!(
                    "Success {} · failure {} · unknown {}",
                    count(parts[0]),
                    count(parts[1]),
                    count(parts[2])
                )),
                muted("An exact share is unavailable"),
            ],
        );
    }
    Panel::chart(
        "DIAGNOSTIC OUTCOMES",
        sample,
        format!("{} lifetime occurrences", count(total)),
        "Count",
        [
            Category::count("Success", parts[0].value.get(), MINT),
            Category::count("Failure", parts[1].value.get(), AMBER),
            Category::count("Unknown", parts[2].value.get(), EDGE),
        ],
    )
}
