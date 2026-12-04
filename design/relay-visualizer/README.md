<!-- SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved. -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Relay Visualizer — native Ratatui design mockup

This standalone Ratatui fixture uses the same renderer as `nemo-relay
diagnostics --viewer`. It supplies illustrative data for Overview,
Observability Plugin, and Hardware Plugin. See the [design rulebook](DESIGN.md)
for the shared UI and how to add a plugin page.

For a live view, build the CLI with `just --set package_profile dev build-cli`
from the repository root, then attach it to an existing local listener:

```bash
./target/debug/nemo-relay diagnostics --viewer --gateway-url http://127.0.0.1:4040
```

The live viewer shows authorized diagnostic occurrences, public worker status,
and available resource memory. The fixture includes proposed telemetry such as
LLM usage and CPU metrics for layout exploration.

![Overview](frames-v3/overview-120x32.png)

![Observability Plugin](frames-v3/observability-120x44.png)

![Hardware Plugin](frames-v3/hardware-120x44.png)

From this directory, run `./run.sh` in a terminal (Rust 1.96.1). The first run
may download dependencies. Recommended size: 120 columns × 44 rows;
minimum: 80 × 24. Narrower supported layouts stack panels and scroll vertically.

- Tab / Shift+Tab / arrows left-right: switch pages.
- Up/down, j/k, Page Up/Down, Home/End: scroll.
- Doctor shows a completed startup check. s: explicitly recheck setup.
- r: refresh runtime fixtures only; it leaves the Doctor result unchanged.
- Space: cycle runtime refresh 1s → 5s → 20s → paused (default 5s).
- d: toggle source details. All pages share the refresh cadence.
- q / Escape / Ctrl+C: exit and restore the terminal.

The header shows the fixture Relay version and instance UUID. The current UTC
clock sits beside the timer below the tabs.
The timer spans six automatic refreshes. Stacked squares mark elapsed time,
green squares mark scheduled polls, and the strip clears at the end of the
sweep. Pausing, changing the cadence, or refreshing manually clears the strip.
Each panel also shows its sample age and progress toward the next viewer poll.
Hardware samples follow their own source cadence, and Doctor refreshes manually.
The mockup performs no local probes or network calls.

Each composition grid uses larger square points across about a third of its
panel. The point count adapts to the terminal width. The adjacent legend shows
the percentage and absolute value for each category, including categories too
small to fill a point.
Call and token shares use observed completions and reported usage, respectively.
Separate usage and pricing coverage grids show the share of LLM calls with
reported usage or available pricing.
Overview shows passed and skipped Doctor checks as a grid alongside textual
connection and diagnostic status. Hardware has a separate process coverage grid.
Its resource grids use reported capacity or the combined rate in the sampled pair.

The live PoC replaces the displayed snapshot at each refresh. Diagnostic
snapshots can contain cumulative counters and a bounded page of recent events.
The mockup uses composition and capacity charts for this snapshot model.

Screenshots come from Ratatui's TestBackend. Export the current cell buffers
with `./run.sh --export /path/to/frames` and render the PNGs on macOS with
`uv run --no-project --with pillow python render_frames.py /path/to/frames`.
