// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Available resource memory and process coverage.
use super::{
    super::ui::{
        AMBER, CHART_HEIGHT, CYAN, Category, EDGE, Freshness, MINT, Page, Panel, PanelRow, bold,
        muted, plain,
    },
    State, reason, unavailable,
};
use nemo_relay_types::diagnostics::{
    ResourceMemoryMeasurement, ResourceMemoryNumber, ResourceMemoryUnit,
};
use ratatui::text::Line;
use std::time::{Duration, Instant};

impl State {
    pub(super) fn hardware(&self, now: Instant) -> Page {
        if self.cached_worker {
            return Page::new(
                "HARDWARE PLUGIN",
                vec![PanelRow::single(
                    6,
                    unavailable(
                        "RESOURCE MEMORY",
                        Freshness::Static,
                        "The daemon's cached worker route does not expose resource memory",
                    ),
                )],
            );
        }
        let Some((read, page)) = self
            .memory
            .as_ref()
            .and_then(|read| read.result.as_ref().ok().map(|page| (read, page)))
        else {
            return Page::new(
                "HARDWARE PLUGIN",
                vec![PanelRow::single(
                    6,
                    unavailable(
                        "RESOURCE MEMORY",
                        Freshness::Poll(None),
                        reason(
                            self.memory.as_ref(),
                            "Waiting for resource memory inspection",
                        ),
                    ),
                )],
            );
        };
        let resource = &page.resource;
        let freshness = Freshness::Poll(
            resource
                .age_millis
                .map(|age| Duration::from_millis(age.get()).saturating_add(read.age(now))),
        );
        let mut overview = vec![plain(format!("Availability · {:?}", resource.availability))];
        if resource.stale {
            overview.push(Line::from(bold("Stale resource sample", AMBER)));
        }
        let Some(sample) = &resource.sample else {
            overview.push(muted("No resource sample has been published"));
            return Page::new(
                "HARDWARE PLUGIN",
                vec![PanelRow::single(
                    6,
                    Panel::text("RESOURCE MEMORY", freshness, overview),
                )],
            );
        };
        overview.push(plain(format!(
            "Scope · {:?} · {:?}",
            sample.measurement_scope, resource.association
        )));
        if let Some(root) = sample.root {
            overview.push(plain(format!("Measured root PID · {}", root.process_id)));
        }
        let coverage = match (sample.sampled_processes, sample.visible_processes) {
            (Some(sampled), Some(total)) if sampled.get() <= total.get() => Panel::chart(
                "PROCESS COVERAGE",
                freshness,
                format!("{}/{} processes sampled", sampled.get(), total.get()),
                "Processes",
                [
                    Category::count("Sampled", sampled.get(), CYAN),
                    Category::count("Not sampled", total.get() - sampled.get(), EDGE),
                ],
            ),
            _ => unavailable(
                "PROCESS COVERAGE",
                freshness,
                "Process sampling denominator unavailable",
            ),
        };
        let m = &sample.memory;
        let process_memory = [
            ("Resident", m.resident),
            ("Private", m.private),
            ("Physical footprint", m.physical_footprint),
        ]
        .into_iter()
        .filter_map(|(label, value)| {
            value.map(|value| plain(format!("{label} · {}", measurement(value))))
        })
        .collect::<Vec<_>>();
        let process_memory = if process_memory.is_empty() {
            unavailable(
                "PROCESS MEMORY",
                freshness,
                "No process memory fields were reported",
            )
        } else {
            Panel::text("PROCESS MEMORY", freshness, process_memory)
        };
        Page::new("HARDWARE PLUGIN", vec![
            PanelRow::pair(CHART_HEIGHT, Panel::text("RESOURCE MEMORY", freshness, overview), coverage),
            PanelRow::pair(CHART_HEIGHT,
                capacity("HOST / SYSTEM MEMORY", freshness, m.system_used, m.system_total, CYAN),
                capacity("ENVIRONMENT / MEMORY", freshness, m.environment_accounted, m.limit, MINT),
            ),
            PanelRow::pair(6, process_memory, Panel::text("OTHER RESOURCES", Freshness::Static, vec![
                muted("CPU, filesystem, I/O, network, and GPU totals are unavailable from this memory projection."),
            ])),
        ]).with_details(vec![
            plain(format!("Resource scope · {:?} · collector {}", sample.measurement_scope, sample.collector_instance_id)),
            muted("Displayed fields preserve the memory projection's scope and units."),
        ])
    }
}

fn measurement(value: ResourceMemoryMeasurement) -> String {
    let unit = match value.unit {
        ResourceMemoryUnit::Capacity(unit) => unit.as_str(),
        ResourceMemoryUnit::Duration(unit) => unit.as_str(),
        ResourceMemoryUnit::Count(unit) => unit.as_str(),
    };
    let amount = match value.value {
        ResourceMemoryNumber::Integer(value) => value.get().to_string(),
        ResourceMemoryNumber::Decimal(value) if value.is_finite() => value.to_string(),
        _ => return "Unavailable".into(),
    };
    format!("{amount} {unit}")
}

fn capacity(
    title: &'static str,
    sample: Freshness,
    used: Option<ResourceMemoryMeasurement>,
    total: Option<ResourceMemoryMeasurement>,
    color: ratatui::style::Color,
) -> Panel {
    let broken = || {
        let mut lines = vec![muted("Comparable capacity was not reported")];
        if let Some(used) = used {
            lines.push(plain(format!("Used · {}", measurement(used))));
        }
        Panel::text(title, sample, lines)
    };
    let (Some(used), Some(total)) = (used, total) else {
        return broken();
    };
    let ResourceMemoryUnit::Capacity(unit) = used.unit else {
        return broken();
    };
    if used.unit != total.unit || used.measurement_scope != total.measurement_scope {
        return broken();
    }
    let (used_weight, remaining_weight, used_exact, remaining_exact) =
        match (used.value, total.value) {
            (ResourceMemoryNumber::Integer(used), ResourceMemoryNumber::Integer(total))
                if total.get() > 0 && used.get() <= total.get() =>
            {
                let remaining = total.get() - used.get();
                (
                    used.get(),
                    remaining,
                    used.get().to_string(),
                    remaining.to_string(),
                )
            }
            (ResourceMemoryNumber::Decimal(used), ResourceMemoryNumber::Decimal(total))
                if used.is_finite()
                    && total.is_finite()
                    && used >= 0.0
                    && total > 0.0
                    && used <= total =>
            {
                let used_weight = ((used / total) * 1_000_000.0).round() as u64;
                (
                    used_weight,
                    1_000_000 - used_weight,
                    used.to_string(),
                    format!("{:.2}", total - used),
                )
            }
            _ => return broken(),
        };
    Panel::chart(
        title,
        sample,
        format!("Capacity · {}", measurement(total)),
        unit.as_str(),
        [
            Category::new("Used", used_weight, used_exact, color),
            Category::new("Remaining", remaining_weight, remaining_exact, EDGE),
        ],
    )
}
