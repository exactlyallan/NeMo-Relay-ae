<!-- SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved. -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Relay Visualizer Design Rulebook

## Page and panel layout

- Use the shared Ratatui renderer for the fixture and live CLI. It owns the
  terminal palette, header, tabs, progress strip, scrolling, and panel chrome.
- Show the selected Relay version and instance ID when the listener supplies
  them. Show the current UTC clock beside the refresh strip.
- Use flat green tabs, with the brightest fill on the selected tab. Keep the
  canvas black, outlines muted, and interaction keys green. Reserve the
  saturated chart colors for data categories and amber for actionable issues.
- Use compact bracketed keycaps such as `[tab]` with dim action labels. Show
  the selected rate as `interval·5s` and place panel-specific keys with their panels.
- Use two equal columns from 100 cells wide. Pack column panels from the
  left and leave an unused slot after the last column panel when the count is
  odd. A dot grid always occupies one column. At narrower sizes, stack the
  panels and cap each chart at 59 cells so its legend has room.
- Inset the contents of every panel by one cell on each side. Keep the header,
  tabs, and timer in view while panels scroll. Show source details when
  available, followed by a blank line and a solid `EOF` rule.
- Use a text panel for direct states, errors, and scalar measurements. Use a
  full-height dot grid in the left third for a composition with a defined
  denominator. Put the total and legend on the right. Show the type, share,
  and absolute value. The grid rounds to the available cells. Size each row
  for its longest legend, including a line each for the total and column
  labels and two lines for the panel borders. The renderer adds the padding
  to that height.
- Give measurements with different scopes, units, or denominators separate
  panels. A count without a known denominator belongs in text. Preserve exact
  counts and show saturated values as lower bounds.

## Sources and refresh

- Keep access, parsing, validation, and aggregation in source adapters. Build
  display-ready pages from typed evidence. The renderer consumes pages without
  contacting sources.
- Label the sampled scope and expose unavailable, partial, or stale evidence.
  Preserve valid zeroes. Use fixture data only in the standalone fixture.
- Poll existing listeners through their documented read contracts. Public
  health and worker status remain independent of authenticated diagnostics.
  Render only the approved numeric and status fields from diagnostic evidence.
- Use monotonic elapsed time for sample age and progress. The global strip
  advances across six automatic viewer polls. Use colons for elapsed ticks and
  periods for upcoming ticks in both the strip and panel countdowns. Mark
  poll boundaries green in the global strip through the end of the sweep.
  Polled panels show progress toward
  the next poll and the age of their sample. Manual panels show their
  action key and age in the header after the first completed update. Static
  panels, including source details and informational
  resource notices, have a plain header. Polling does not start collectors or run
  Doctor.
- Each refresh replaces the current sample. Historical charts require a
  source that supplies a time series or a separately designed retention policy.

## Add a plugin page

1. Identify its owning read endpoint, authorization, supported scopes,
   availability states, and field units.
2. Read the endpoint in a source adapter and project its typed evidence in a
   page module under `crates/cli/src/visualizer/model/`. Use the shared text
   or composition panels. Keep transport errors and raw event content out of
   terminal text.
3. Register the page in `State::dashboard`. Use `PanelRow::columns` to pack
   a group of panels and add source details when available. The shared renderer
   derives tab navigation, stacking, and scroll bounds from the page list.
   Page registration is compiled into the CLI.
4. Add deterministic fixture data for the new page. Check its label, zero and
   unavailable states, refresh behavior, and layout at 120 × 44 and 80 × 24.
   Exercise the actual read route for live adapters.
