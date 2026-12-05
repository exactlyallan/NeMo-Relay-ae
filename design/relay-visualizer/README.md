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

The live viewer shows authorized gateway call and token totals, diagnostic
occurrences, public worker status, and available resource memory. The fixture
also includes illustrative pricing, latency, and CPU metrics.

![Overview](frames-v3/overview-120x32.png)

![Observability Plugin](frames-v3/observability-120x44.png)

![Hardware Plugin](frames-v3/hardware-120x44.png)

From this directory, run `./run.sh` in a terminal (Rust 1.96.1). The first run
may download dependencies. Recommended size: 120 columns × 44 rows;
minimum: 80 × 24. Narrower supported layouts stack panels and scroll vertically.

- Tab / Shift+Tab / arrows left-right: switch pages.
- Up/down, j/k, Page Up/Down, Home/End: scroll.
- Doctor shows a completed fixture check. d: recheck setup.
- r: refresh runtime fixtures only; it leaves the Doctor result unchanged.
- Space: cycle runtime refresh 1s → 5s → 20s → paused (default 5s).
- q / Escape / Ctrl+C: exit and restore the terminal.

Source details appear below the panels with a plain header. A solid EOF rule
marks the end of the scrollable content.

The header shows the fixture Relay version and instance UUID. The current UTC
clock sits beside the timer below the tabs.
The timer spans six automatic refreshes and uses the same colon and period
marks as the panel countdowns. A scheduled poll starts as a green period and
becomes a green colon when reached. The strip resets at the end of the sweep,
when you pause, change the cadence, or refresh manually.
Polled panels show their sample age and progress toward the next viewer poll.
Hardware samples follow their own source cadence, and Doctor refreshes manually.
The mockup performs no local probes or network calls.

Each composition grid uses larger square points across about a third of a
column-width panel. Panels pack from the left and have one cell of inner
padding. The point count adapts to the available chart width. The adjacent
legend shows the percentage and absolute value for each category, including
categories too small to fill a point.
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
