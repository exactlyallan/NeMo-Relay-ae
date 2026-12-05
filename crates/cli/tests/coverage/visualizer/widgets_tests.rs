// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn rounded_dots_and_legend_each_add_up_to_a_hundred_percent() {
    let memory = [
        Category::count("Accounted", 11, MINT),
        Category::count("Headroom", 69, EDGE),
    ];
    assert_eq!(apportion(&memory, 80, 95), [13, 82]);
    assert_eq!(apportion(&memory, 80, 1_000), [138, 862]);
}

#[test]
fn rare_and_absent_categories_are_distinct() {
    let events = [
        Category::count("Rare", 1, AMBER),
        Category::count("Common", 9_999, CYAN),
        Category::count("Absent", 0, EDGE),
    ];
    assert_eq!(apportion(&events, 10_000, 100), [0, 100, 0]);
    assert_eq!(share(1, 10_000, 0), "<0.1%");
    assert_eq!(share(0, 10_000, 0), "0.0%");
    assert_eq!(share(0, 0, 0), "—");
}

#[test]
fn a_paired_panel_preserves_large_exact_values() {
    let area = Rect::new(0, 0, 47, 5);
    let mut buffer = Buffer::empty(area);
    let categories = [Category::count("Success", u64::MAX, MINT)];
    composition(area, &mut buffer, "Occurrences", "Count", &categories);

    let legend: String = (0..area.width).map(|x| buffer[(x, 2)].symbol()).collect();
    assert!(legend.contains("Success"));
    assert!(legend.contains("100.0%"));
    assert!(legend.contains(&u64::MAX.to_string()), "{legend}");
}

#[test]
fn a_zero_total_keeps_its_summary_and_has_no_share() {
    let area = Rect::new(0, 0, 47, 5);
    let mut buffer = Buffer::empty(area);
    let categories = [Category::count("Input", 0, CYAN)];
    composition(area, &mut buffer, "Total tokens · 0", "Tokens", &categories);

    let screen: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(screen.contains("Total tokens · 0"));
    assert!(screen.contains("—"));
}
