// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Gateway call and token totals, diagnostic outcomes, and retention coverage.
use super::{
    super::ui::{
        AMBER, CHART_HEIGHT, CYAN, Category, EDGE, Freshness, MINT, Page, Panel, PanelRow, VIOLET,
        muted, plain,
    },
    State, count, label, reason, unavailable,
};
use nemo_relay_types::diagnostics::{DiagnosticCount, DiagnosticNumber, DiagnosticTotals};
use ratatui::style::Color;
use std::time::Instant;

impl State {
    pub(super) fn observability(&self, now: Instant) -> Page {
        let mut panels = self.activity_panels(now);
        let sample = self.snapshot_sample(now);
        let Some(page) = self
            .snapshot
            .as_ref()
            .and_then(|read| read.result.as_ref().ok())
        else {
            panels.push(unavailable(
                "DIAGNOSTIC OUTCOMES",
                sample,
                reason(self.snapshot.as_ref(), "Waiting for an authorized snapshot"),
            ));
            return Page::new(
                "OBSERVABILITY PLUGIN",
                PanelRow::columns(CHART_HEIGHT, panels),
            )
            .with_details(vec![muted(
                "Call totals cover delivered scope ends in the gateway.",
            )]);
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
        panels.extend([outcomes(totals, sample), evidence]);
        Page::new(
            "OBSERVABILITY PLUGIN",
            PanelRow::columns(CHART_HEIGHT, panels),
        )
        .with_details(vec![
            plain(format!(
                "Source · {} · {}",
                label(&snapshot.source.process_role),
                snapshot.source.instance_id
            )),
            muted("Activity counts delivered scope ends over the gateway lifetime."),
        ])
    }

    fn activity_panels(&self, now: Instant) -> Vec<Panel> {
        if self.daemon {
            return vec![unavailable(
                "GATEWAY ACTIVITY",
                Freshness::Static,
                "Gateway activity is unavailable through daemon inspection",
            )];
        }
        let Some((read, totals)) = self
            .activity
            .as_ref()
            .and_then(|read| read.result.as_ref().ok().map(|totals| (read, totals)))
        else {
            return vec![unavailable(
                "GATEWAY ACTIVITY",
                Freshness::Poll(None),
                reason(self.activity.as_ref(), "Waiting for gateway activity"),
            )];
        };
        let sample = Freshness::Poll(Some(read.age(now)));
        let calls = activity_chart(
            "COMPLETED CALLS",
            sample,
            "Total calls",
            "Calls",
            &[
                ("LLM", totals.llm_calls, CYAN),
                ("Tool", totals.tool_calls, VIOLET),
            ],
        );
        let tokens = activity_chart(
            "REPORTED TOKENS",
            sample,
            "Total tokens",
            "Tokens",
            &[
                ("Input", totals.input_tokens, CYAN),
                ("Output", totals.output_tokens, MINT),
                ("Total only", totals.unsplit_tokens, VIOLET),
            ],
        );
        let coverage = usage_coverage(totals.llm_calls, totals.calls_with_usage, sample);
        vec![calls, tokens, coverage]
    }
}

fn activity_chart(
    title: &'static str,
    sample: Freshness,
    summary: &str,
    unit: &'static str,
    parts: &[(&str, DiagnosticCount, Color)],
) -> Panel {
    if parts.iter().any(|(_, amount, _)| amount.saturated) {
        return Panel::text(
            title,
            sample,
            parts
                .iter()
                .map(|(label, amount, _)| plain(format!("{label} · {}", count(*amount))))
                .collect(),
        );
    }
    let total: u128 = parts
        .iter()
        .map(|(_, amount, _)| u128::from(amount.value.get()))
        .sum();
    Panel::chart(
        title,
        sample,
        format!("{summary} · {total}"),
        unit,
        parts
            .iter()
            .map(|&(label, amount, color)| Category::count(label, amount.value.get(), color))
            .collect::<Vec<_>>(),
    )
}

fn usage_coverage(llm: DiagnosticCount, reported: DiagnosticCount, sample: Freshness) -> Panel {
    if !llm.saturated
        && !reported.saturated
        && let Some(unreported) = llm.value.get().checked_sub(reported.value.get())
    {
        return activity_chart(
            "USAGE COVERAGE",
            sample,
            "LLM calls observed",
            "Calls",
            &[
                ("Complete", reported, MINT),
                (
                    "Incomplete",
                    DiagnosticCount {
                        value: DiagnosticNumber::new(unreported),
                        saturated: false,
                    },
                    EDGE,
                ),
            ],
        );
    }
    Panel::text(
        "USAGE COVERAGE",
        sample,
        vec![
            plain(format!("Observed · {}", count(llm))),
            plain(format!("Complete · {}", count(reported))),
            muted("Exact coverage unavailable"),
        ],
    )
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
