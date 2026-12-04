// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Deterministic data for the shared live Visualizer renderer.
use crate::{
    Fixture,
    ui::{
        self, AMBER, CHART_HEIGHT, CYAN, Category, Dashboard, EDGE, FG, Freshness, MINT, Page,
        Panel, PanelRow, SOFT, VIOLET, bold, muted, plain, shortcut, span,
    },
};
use ratatui::text::Line;
use std::time::Instant;

pub(super) fn dashboard(fixture: &Fixture, now: Instant) -> Dashboard {
    let runtime = Freshness::Poll(Some(now.saturating_duration_since(fixture.sampled_at)));
    let doctor = Freshness::Manual(Some(now.saturating_duration_since(fixture.setup_at)));
    let hardware_sample = Freshness::Poll(Some(fixture.hardware_age(now)));
    Dashboard {
        identity: "Relay v0.11.0 · ID 019b76a9-6c40-7342-9df2-1c5fd3ab84c0".into(),
        target: "mock managed daemon · 127.0.0.1:10011".into(),
        pages: vec![
            overview(fixture, now, runtime, doctor),
            observability(fixture, runtime),
            hardware(hardware_sample),
        ],
    }
}

fn overview(fixture: &Fixture, now: Instant, runtime: Freshness, doctor: Freshness) -> Page {
    let requests = u64::from(fixture.sample == 0);
    let connection = Panel::text(
        "CONNECTION",
        runtime,
        vec![
            Line::from(bold("● Connected", MINT)),
            plain("1 worker"),
            plain(format!(
                "{requests} request{} in flight",
                if requests == 1 { "" } else { "s" }
            )),
        ],
    );
    let sessions = Panel::text(
        "WORKER / SESSIONS",
        runtime,
        vec![
            Line::from(vec![bold("● Ready", MINT), span(" · PID 4821", SOFT)]),
            plain("Control connected"),
            plain("2 connections · selected worker"),
        ],
    );
    let setup = Panel::chart(
        "DOCTOR / SETUP",
        doctor,
        format!("Local account dev · check {}", fixture.setup_runs),
        "Checks",
        [
            Category::count("Passed", 3, MINT),
            Category::count("Skipped", 1, EDGE),
        ],
    )
    .with_notes(vec![
        muted("Config · integration · plugins"),
        muted("Network probes (offline)"),
        Line::from(Vec::from(shortcut("s", "recheck setup"))),
    ]);
    let cache_age = (3 + fixture.sampled_at.duration_since(fixture.started).as_secs()) % 5;
    let cache_age = cache_age as f64
        + 0.2
        + now
            .saturating_duration_since(fixture.sampled_at)
            .as_secs_f64();
    let findings = Panel::text(
        "DIAGNOSTICS",
        runtime,
        vec![
            Line::from(bold("● Recording enabled", MINT)),
            Line::from(bold("! Earlier request timeout", AMBER)),
            plain("1 failure at 14:21 UTC · recovery unknown"),
            muted(format!("Worker cache {cache_age:.1}s old · collection OK")),
        ],
    );
    Page::new(
        "OVERVIEW",
        vec![
            PanelRow::pair(5, connection, sessions),
            PanelRow::pair(9, setup, findings),
        ],
    )
    .with_details(
        runtime,
        vec![
            plain("cli.upstream.response_failed · timeout · 1 occurrence"),
            muted("Selected managed daemon · fixture evidence"),
        ],
    )
}

fn observability(fixture: &Fixture, sample: Freshness) -> Page {
    let activity = match fixture.sample {
        0 => vec![
            bold("1 ACTIVE LLM", CYAN),
            span("  claude-sonnet-4-20250514  ", FG),
            span("4.2s elapsed", SOFT),
        ],
        1 => vec![span("No open calls observed", FG)],
        _ => vec![
            bold("1 ACTIVE TOOL", VIOLET),
            span("  read_file  ", FG),
            span(fixture.tool_elapsed(), SOFT),
        ],
    };
    let active = Panel::text(
        "WORK NOW",
        sample,
        vec![
            Line::from(activity),
            muted("coding-session · observed lifecycle events"),
        ],
    );
    let llm = if fixture.sample == 0 { 18 } else { 19 };
    let tools = [
        Category::count("read_file", 21, CYAN),
        Category::count("bash", 12, VIOLET),
        Category::count("apply_patch", 9, AMBER),
    ];
    let total_tools: u64 = tools.iter().map(|tool| tool.weight).sum();
    let calls = Panel::chart(
        "COMPLETED CALLS",
        sample,
        format!("{} observed calls", llm + total_tools),
        "Calls",
        [
            Category::count("LLM", llm, CYAN),
            Category::count("Tool", total_tools, VIOLET),
        ],
    );
    let token_breakdown = [
        Category::count(
            "Uncached input",
            if fixture.sample == 0 { 4600 } else { 7800 },
            CYAN,
        ),
        Category::count("Cache read", 8200, VIOLET),
        Category::count(
            "Output",
            if fixture.sample == 0 { 4200 } else { 4360 },
            MINT,
        ),
    ];
    let reported_tokens: u64 = token_breakdown.iter().map(|category| category.weight).sum();
    let tokens = Panel::chart(
        "REPORTED TOKENS",
        sample,
        format!("{reported_tokens} tokens reported"),
        "Tokens",
        token_breakdown,
    );
    let tool_calls = Panel::chart(
        "COMPLETED TOOL CALLS",
        sample,
        format!("{total_tools} observed tool calls"),
        "Calls",
        tools,
    );
    let (full, first) = if fixture.sample == 0 {
        (2400, 380)
    } else {
        (6100, 420)
    };
    let latency = Panel::chart(
        "LAST LLM / LATENCY",
        sample,
        format!("{full} ms full call"),
        "Duration",
        [
            Category::new("First chunk", first, format!("{first} ms"), CYAN),
            Category::new(
                "After chunk",
                full - first,
                format!("{} ms", full - first),
                VIOLET,
            ),
        ],
    );
    let token_reports = llm - 1;
    let usage = Panel::chart(
        "USAGE COVERAGE",
        sample,
        format!("{token_reports}/{llm} LLM calls reported"),
        "LLM calls",
        [
            Category::count("Reported", token_reports, CYAN),
            Category::count("Missing", llm - token_reports, EDGE),
        ],
    );
    let estimate = if fixture.sample == 0 {
        "0.084"
    } else {
        "0.096"
    };
    let priced = llm - 2;
    let pricing = Panel::chart(
        "COST / PRICING COVERAGE",
        sample,
        format!("USD {estimate} estimated"),
        "LLM calls",
        [
            Category::count("Priced", priced, VIOLET),
            Category::count("Unpriced", llm - priced, EDGE),
        ],
    );
    let delivery = Panel::text(
        "EXPORT DELIVERY",
        sample,
        vec![
            Line::from(bold("! 1 earlier export failure", AMBER)),
            muted("Recovery and collector acceptance unknown"),
        ],
    );
    Page::new(
        "OBSERVABILITY PLUGIN",
        vec![
            PanelRow::single(4, active),
            PanelRow::pair(CHART_HEIGHT, calls, tokens),
            PanelRow::pair(CHART_HEIGHT, tool_calls, latency),
            PanelRow::pair(CHART_HEIGHT, usage, pricing),
            PanelRow::single(4, delivery),
        ],
    )
    .with_details(
        sample,
        vec![
            plain("Captured lifecycle events since 14:14 UTC"),
            muted("Token shares cover reported usage. Pricing coverage is shown above."),
        ],
    )
}

fn hardware(sample: Freshness) -> Page {
    let process = Panel::text(
        "PROCESS TREE / PID 4821 / LINUX",
        sample,
        vec![
            plain("Owned Linux cgroup"),
            plain("620 MiB resident · 42 threads · 138 FDs · 0 OOM"),
            muted("GPU unavailable · coverage varies by field"),
        ],
    );
    let coverage = Panel::chart(
        "PROCESS COVERAGE",
        sample,
        "7/8 processes sampled",
        "Processes",
        [
            Category::count("Sampled", 7, CYAN),
            Category::count("Not sampled", 1, EDGE),
        ],
    );
    let cpu = Panel::chart(
        "PROCESS TREE / CPU",
        sample,
        "4.0 logical CPUs",
        "CPU",
        [
            Category::new("In use", 14, "1.4", CYAN),
            Category::new("Headroom", 26, "2.6", EDGE),
        ],
    );
    let environment = Panel::chart(
        "ENVIRONMENT / MEMORY",
        sample,
        "8.0 GiB cgroup limit",
        "Memory",
        [
            Category::new("Accounted", 11, "1.1 GiB", MINT),
            Category::new("Headroom", 69, "6.9 GiB", EDGE),
        ],
    );
    let system = Panel::chart(
        "HOST / SYSTEM MEMORY",
        sample,
        "64.0 GiB system-wide",
        "Memory",
        [
            Category::new("Used", 18, "18.0 GiB", CYAN),
            Category::new("Available", 44, "44.0 GiB", EDGE),
            Category::new("Remainder", 2, "2.0 GiB", AMBER),
        ],
    );
    let filesystem = Panel::chart(
        "FILESYSTEM / WORKSPACE",
        sample,
        "512 GiB configured",
        "Space",
        [
            Category::new("Used", 392, "392 GiB", CYAN),
            Category::new("Available", 120, "120 GiB", MINT),
        ],
    );
    // Weights use tenths of a KiB/s so each displayed pair shares one denominator.
    let network = Panel::chart(
        "HOST / NETWORK",
        sample,
        "System-wide · 0 RX/TX errors",
        "Rate",
        [
            Category::new("Receive", 21_504, "2.1 MiB/s", CYAN),
            Category::new("Transmit", 800, "80 KiB/s", VIOLET),
        ],
    );
    let disk = Panel::chart(
        "PROCESS TREE / DISK I/O",
        sample,
        "Sampled I/O rates",
        "Rate",
        [
            Category::new("Read", 12_288, "1.2 MiB/s", CYAN),
            Category::new("Write", 3_200, "320 KiB/s", VIOLET),
        ],
    );
    Page::new(
        "HARDWARE PLUGIN",
        vec![
            PanelRow::pair(CHART_HEIGHT, process, coverage),
            PanelRow::pair(CHART_HEIGHT, cpu, environment),
            PanelRow::pair(CHART_HEIGHT, system, filesystem),
            PanelRow::pair(CHART_HEIGHT, network, disk),
        ],
    )
    .with_details(
        sample,
        vec![
            ui::plain("Linux process tree · owned cgroup"),
            muted("Network and memory are host-wide. Disk I/O is process-tree scoped."),
        ],
    )
}
