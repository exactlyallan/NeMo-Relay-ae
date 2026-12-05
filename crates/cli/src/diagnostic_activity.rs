// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Fixed-size gateway activity accounting from delivered, sanitized lifecycle events.

use nemo_relay_runtime::api::subscriber::{deregister_subscriber, register_subscriber};
use nemo_relay_types::{
    api::event::{Event, ScopeCategory},
    diagnostics::DiagnosticCount,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Activity {
    pub(crate) llm_calls: DiagnosticCount,
    pub(crate) tool_calls: DiagnosticCount,
    pub(crate) calls_with_usage: DiagnosticCount,
    pub(crate) input_tokens: DiagnosticCount,
    pub(crate) output_tokens: DiagnosticCount,
    pub(crate) unsplit_tokens: DiagnosticCount,
}

const SUBSCRIBER: &str = "cli.diagnostics.activity";

pub(crate) struct Subscription;

impl Subscription {
    pub(crate) fn register(
        activity: Arc<Mutex<Activity>>,
    ) -> nemo_relay_types::error::Result<Self> {
        register_subscriber(SUBSCRIBER, Arc::new(move |event| observe(&activity, event)))?;
        Ok(Self)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = deregister_subscriber(SUBSCRIBER);
    }
}

fn observe(activity: &Mutex<Activity>, event: &Event) {
    if event.scope_category() != Some(ScopeCategory::End) {
        return;
    }
    match event.category().map(|category| category.as_str()) {
        Some("llm") => {
            let usage = reported_usage(event);
            let mut activity = activity.lock().unwrap_or_else(|e| e.into_inner());
            activity.llm_calls.add(1);
            if let Some(usage) = usage {
                activity.calls_with_usage.add(1);
                match usage {
                    ReportedUsage::Split { input, output } => {
                        activity.input_tokens.add(input);
                        activity.output_tokens.add(output);
                    }
                    ReportedUsage::Total(total) => activity.unsplit_tokens.add(total),
                }
            }
        }
        Some("tool") => activity
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tool_calls
            .add(1),
        _ => {}
    }
}

enum ReportedUsage {
    Split { input: u64, output: u64 },
    Total(u64),
}

fn reported_usage(event: &Event) -> Option<ReportedUsage> {
    // Consume the already-normalized annotation. The accumulator never retains event data.
    let response = event.annotated_response()?.as_ref();
    let usage = response.usage.as_ref()?;
    let input = nemo_relay_observability::input_tokens_including_cache(
        Some(event.name()),
        Some(response),
        usage,
    );
    let total = nemo_relay_observability::total_tokens_including_cache(
        Some(event.name()),
        Some(response),
        usage,
    );
    match (input, usage.completion_tokens, total) {
        (Some(input), Some(output), total)
            if total.is_none_or(|total| input.checked_add(output) == Some(total)) =>
        {
            Some(ReportedUsage::Split { input, output })
        }
        (_, _, Some(total)) => Some(ReportedUsage::Total(total)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/coverage/shared/diagnostic_activity_tests.rs"]
mod tests;
