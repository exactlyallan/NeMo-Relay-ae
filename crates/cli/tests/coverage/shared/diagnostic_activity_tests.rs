// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

use super::*;
use nemo_relay_types::{
    api::event::{CategoryProfile, EventCategory, ScopeEvent},
    codec::response::{AnnotatedLlmResponse, Usage},
};

fn event(phase: ScopeCategory, category: EventCategory, usage: Option<Usage>) -> Event {
    let profile = usage.map(|usage| CategoryProfile {
        annotated_response: Some(Arc::new(AnnotatedLlmResponse {
            usage: Some(usage),
            ..Default::default()
        })),
        ..Default::default()
    });
    Event::Scope(ScopeEvent {
        base: nemo_relay_types::api::event::BaseEvent::builder()
            .name("openai")
            .build(),
        scope_category: phase,
        attributes: Vec::new(),
        category,
        category_profile: profile,
    })
}

#[test]
fn only_lifecycle_ends_count_and_usage_keeps_its_reported_denominator() {
    let activity = Mutex::new(Activity::default());
    let llm = EventCategory::llm;
    let tool = EventCategory::tool;
    observe(&activity, &event(ScopeCategory::Start, llm(), None));
    observe(&activity, &event(ScopeCategory::Start, tool(), None));
    observe(&activity, &event(ScopeCategory::End, tool(), None));
    for usage in [
        Some(Usage {
            prompt_tokens: Some(7),
            completion_tokens: Some(5),
            cache_read_tokens: Some(2),
            total_tokens: Some(12),
            ..Default::default()
        }),
        Some(Usage {
            prompt_tokens: Some(1),
            completion_tokens: Some(2),
            total_tokens: Some(10),
            ..Default::default()
        }),
        Some(Usage {
            total_tokens: Some(0),
            ..Default::default()
        }),
        Some(Usage {
            prompt_tokens: Some(9),
            ..Default::default()
        }),
        None,
    ] {
        observe(&activity, &event(ScopeCategory::End, llm(), usage));
    }
    let activity = activity.into_inner().unwrap();
    assert_eq!(activity.llm_calls.value.get(), 5);
    assert_eq!(activity.tool_calls.value.get(), 1);
    assert_eq!(activity.calls_with_usage.value.get(), 3);
    assert_eq!(activity.input_tokens.value.get(), 7);
    assert_eq!(activity.output_tokens.value.get(), 5);
    assert_eq!(activity.unsplit_tokens.value.get(), 10);
}
