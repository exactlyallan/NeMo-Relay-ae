// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Connection, worker activity, diagnostic status, and offline setup.
use super::{
    super::ui::{
        AMBER, Category, EDGE, Freshness, MINT, Page, Panel, PanelRow, VIOLET, bold, muted, plain,
        shortcut,
    },
    State, count, label, reason, unavailable,
};
use ratatui::text::Line;
use std::time::Instant;

impl State {
    pub(super) fn overview(&self, now: Instant) -> Page {
        let (connection, workers) = match self
            .status
            .as_ref()
            .and_then(|read| read.result.as_ref().ok().map(|status| (read, status)))
        {
            Some((read, status)) => {
                let sample = Freshness::Poll(Some(read.age(now)));
                let mode = status
                    .health
                    .deployment_mode
                    .as_deref()
                    .map_or_else(|| "gateway".into(), label);
                let connection = Panel::text(
                    "CONNECTION",
                    sample,
                    vec![
                        Line::from(bold("● Relay reachable", MINT)),
                        plain(format!("Mode · {mode}")),
                    ],
                );
                let workers = match &status.workers {
                    Some(workers) => {
                        let ready = workers
                            .iter()
                            .filter(|worker| worker.state == "ready" && worker.control_available)
                            .count();
                        let mut lines = vec![plain(format!(
                            "{ready}/{} workers ready with control",
                            workers.len()
                        ))];
                        if let Some(sessions) = status.sessions() {
                            lines.push(plain(format!("{sessions} worker connections")));
                        }
                        if let Some(requests) = status.requests() {
                            lines.push(plain(format!(
                                "{requests} reported worker requests in flight"
                            )));
                        }
                        lines.push(muted("Bypass traffic is outside these counts"));
                        Panel::text("WORKER / SESSIONS", sample, lines)
                    }
                    None => unavailable(
                        "WORKER / SESSIONS",
                        sample,
                        status
                            .worker_error
                            .unwrap_or("Gateway health does not report worker state"),
                    ),
                };
                (connection, workers)
            }
            None => (
                unavailable(
                    "CONNECTION",
                    Freshness::Poll(None),
                    reason(self.status.as_ref(), "Waiting for listener health"),
                ),
                unavailable(
                    "WORKER / SESSIONS",
                    Freshness::Poll(None),
                    "Waiting for a supported worker status response",
                ),
            ),
        };

        let sample = self.snapshot_sample(now);
        let findings = match self
            .snapshot
            .as_ref()
            .and_then(|read| read.result.as_ref().ok())
        {
            Some(page) => {
                let lifetime = &page.snapshot.lifetime;
                let mut lines = vec![
                    plain(format!(
                        "{} lifetime failure occurrences",
                        count(lifetime.totals.failures_total)
                    )),
                    muted("Recorded evidence · current impact unknown"),
                ];
                if let Some(cache) = &page.cache {
                    lines.push(plain(format!(
                        "Worker cache · {}",
                        label(&cache.availability)
                    )));
                }
                if page.snapshot.continuation.is_some()
                    || page.snapshot.coverage.retention.query_truncated
                {
                    lines.push(muted("Partial snapshot page"));
                }
                Panel::text("DIAGNOSTICS", sample, lines)
            }
            None => unavailable(
                "DIAGNOSTICS",
                sample,
                reason(self.snapshot.as_ref(), "Waiting for an authorized snapshot"),
            ),
        };

        Page::new(
            "OVERVIEW",
            vec![
                PanelRow::pair(7, connection, workers),
                PanelRow::pair(9, self.setup(now), findings),
            ],
        )
        .with_details(
            sample,
            vec![
                plain("Status reports listener and worker conditions at read time."),
                muted("Diagnostic counts describe retained source lifetime accounting."),
            ],
        )
    }

    fn setup(&self, now: Instant) -> Panel {
        let action = Line::from(Vec::from(shortcut("s", "check local setup")));
        if self.checking_setup {
            return Panel::text(
                "DOCTOR / SETUP",
                Freshness::Manual(None),
                vec![plain("Running offline Doctor…")],
            );
        }
        if let Some(read) = &self.doctor {
            let sample = Freshness::Manual(Some(read.age(now)));
            return match &read.result {
                Ok(report) => {
                    let [pass, warn, fail, info] = report.counts;
                    Panel::chart(
                        "DOCTOR / SETUP",
                        sample,
                        format!("{} local offline checks", pass + warn + fail + info),
                        "Checks",
                        [
                            Category::count("Passed", pass, MINT),
                            Category::count("Warnings", warn, AMBER),
                            Category::count("Failed", fail, VIOLET),
                            Category::count("Info", info, EDGE),
                        ],
                    )
                    .with_notes(vec![action])
                }
                Err(error) => unavailable("DOCTOR / SETUP", sample, error).with_notes(vec![action]),
            };
        }
        Panel::text(
            "DOCTOR / SETUP",
            Freshness::Manual(None),
            vec![plain("Local account · offline checks"), action],
        )
    }
}
