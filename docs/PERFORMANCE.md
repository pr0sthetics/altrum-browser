# Performance — Phases 4 and 5

> Historical record from before the rename to **Altrum Browser**. The original
> Bowser names, paths and measurements identify the builds that were tested.

This document records how the artwork renderer and the surrounding browser
were measured, what changed, what it bought, and where the costs still are.
Every number below comes from a script run in the development environment on
2026-12-25; raw results are kept next to this file's sources under
`/tmp/opencode/` during the phase and summarised here. Figures that could
not be measured are listed as gaps, not estimated.

**Sections 1–7 are the Phase 4 record** and are unchanged: they describe
the Phase 4 build (`71ab9ae3…`) and what was measured for it. **Section 8
is the Phase 5 record** (Torus/Aurora optimisation, memory benchmark on the
final `0.1.0-alpha.1` binary, and the harness faults found and fixed in
this phase).

## 1. Summary

- The new-tab artwork renderer was rebuilt (glyph-tile renderer, allocation
  and DOM-traffic removal, cheaper maths in hot loops, fewer redundant
  frames, configurable frame-rate cap and render scale, adaptive frame-rate
  lowering). All 26 artwork modes, the picker, live preview and the existing
  customisation parameters are preserved; no mode was removed and no new
  mode was added.
- **Same-conditions A/B, default preset ("balanced"), 25 animated modes:**
  median CPU 32.88 % → 22.95 % of one core
  (-30.2 %), mean 32.32 % → 22.90 %
  (-29.2 %). Per-mode change: median -28.9 %,
  mean -28.9 %; 10 of 25 modes improve by 30 % or
  more and 19 of 25 by 25 % or more. Best: matrix −44.2 %, moire
  −40.0 %, plasma −36.4 %, rain −36.3 %. Worst: **torus −2.9 %**, aurora
  −18.3 %, pipes −20.4 %.
- **Low-power preset** (12 representative modes, including the worst):
  -69.0 % to -41.9 % versus the old renderer, median
  -55.7 %, mean -54.4 %; CPU 14.57 %
  median. This preset halves the render resolution (pixelated on screen)
  and caps the frame rate at 6 fps — visibly softer and slower by design.
- **Against the 30–50 % target:** the default "balanced" preset lands at
  about **29–30 %** — the bottom edge of the target, not the middle. Ten of
  the 25 modes individually clear 30 %, and the low-power preset clears it
  everywhere, but the honest headline for the default configuration is
  "≈30 % less CPU on average", and **torus barely moves** in balanced mode
  (see §3.5). The target was not met by faking numbers or by lowering the
  default quality.
- **Application level:** a fresh window is mapped after a median of
  148.7 ms; idle CPU is 2.4 % with artwork off and
  24.6 % with the horizon artwork animating at the default 12 fps;
  hiding (unmapping) the window drops CPU to 0.12 % and showing it
  again restores the animation (24.5 %); a 150 s run holds
  RSS flat (548.5 → 548.6 MB).
- **Memory:** roughly 550 MB RSS for a single new-tab window in this
  environment (browser process + WebKit processes), and about 190–210 MB
  more for each additional site tab with its own WebKit web process.

## 2. Environment and method

Environment (recorded because CPU percentages are meaningless without it):

- Debian testing/unstable userland, 4 CPU cores, no GPU acceleration (the
  VM has no hardware acceleration for WebKit), single nested X server:
  `Xephyr :98 -screen 1400x1000`, no window manager; Bowser's default
  window size 1280×820 logical pixels.
- WebKitGTK 2.54.5, GTK 3.24.49, libsoup 3.6.5, GLib 2.84.4; build:
  `cargo build --release --locked` (rustc 1.100.1, `opt-level = 2`,
  `lto = "thin"`, `codegen-units = 1`, stripped).
- Artwork CPU: `/tmp/opencode/bench4x.py` — for each row a fresh profile
  with a `config.toml` naming one artwork mode, launch the release binary,
  wait 4 s to settle, then sample CPU ticks (`utime + stime`) of the whole
  process tree (bowser main process plus every WebKit child) over 10 s and
  report percent of **one** core. System load average (1 min) is recorded
  before and after each sample.
- Because the pre-Phase-4 binary was not kept (and machine load differed
  between sessions anyway), the before/after comparison is an **A/B of two
  binaries built from the same current source**, differing only in the
  artwork runtime block of the embedded `app.js`:
  `/tmp/opencode/exp/bowser_old_rel` (old runtime spliced back in) and
  `/tmp/opencode/exp/bowser_new_rel` (new runtime at the time of the A/B,
  i.e. before the later settings-UI rows and the canvas backing-store
  scaling). Rows were run interleaved old/new per mode. The A/B therefore
  measures the renderer itself; the backing-store scaling added afterwards
  is measured only through the preset runs on the current release binary.
- Noise and limits: CPU percentages are noisy at ±1–2 points; load average
  during the A/B ranged from 0.5 to 2.0 across the 54 rows (shown per mode
  in the table). The new runtime's adaptive controller may lower its frame
  rate when frames are slow, so under higher load the new runtime can trade
  smoothness for CPU — that is the intended design, not a measurement
  artefact, but it means the A/B compares "old at fixed settings" with
  "new at its adaptive settings".
- The application-level benchmark (`/tmp/opencode/bench4_app.py`) drives
  the current release binary with keyboard and mouse through xdotool
  against local fixture pages from `tests/e2e/server.py`; it needs the
  same :98 display and records its own numbers in a separate run, so its
  percentages are comparable with the artwork rows only loosely (same
  machine, similar load, different sessions).

## 3. Artwork CPU

### 3.1 Same-conditions A/B — default preset, all 25 animated modes

CPU as percent of one core over 10 s; "old" is the old runtime, "new" the
new runtime with the default preset (balanced: frame cap 30 fps, render
scale 1.0, adaptive frame-rate lowering). Sorted by improvement. Load
columns are the 1-minute load average before each sample.

| Mode | Old % | New % | Change | Load old / new |
| --- | ---: | ---: | ---: | ---: |
| matrix | 36.27 | 20.23 | -44.2 % | 0.86 / 1.06 |
| moire | 39.58 | 23.75 | -40.0 % | 1.59 / 1.69 |
| plasma | 35.44 | 22.54 | -36.4 % | 0.89 / 0.76 |
| rain | 36.45 | 23.23 | -36.3 % | 1.33 / 1.26 |
| waves | 35.44 | 22.94 | -35.3 % | 1.58 / 1.45 |
| life | 30.18 | 19.56 | -35.2 % | 0.67 / 0.52 |
| hyperspace | 26.72 | 17.98 | -32.7 % | 1.30 / 1.39 |
| aquarium | 34.93 | 23.64 | -32.3 % | 1.56 / 1.37 |
| fire | 29.20 | 19.85 | -32.0 % | 1.13 / 0.96 |
| glitch | 37.00 | 25.41 | -31.3 % | 0.47 / 0.60 |
| horizon | 34.35 | 24.15 | -29.7 % | 0.49 / 0.53 |
| vortex | 36.47 | 25.73 | -29.4 % | 1.02 / 1.34 |
| radar | 27.50 | 19.54 | -28.9 % | 0.55 / 0.65 |
| tunnel | 28.99 | 20.62 | -28.9 % | 1.24 / 1.51 |
| terrain | 36.55 | 26.21 | -28.3 % | 1.29 / 1.31 |
| sphere | 29.49 | 21.52 | -27.0 % | 1.54 / 1.93 |
| ocean | 31.83 | 23.32 | -26.7 % | 1.72 / 1.90 |
| city | 32.88 | 24.11 | -26.7 % | 1.71 / 2.03 |
| fractal | 32.20 | 23.93 | -25.7 % | 1.24 / 1.12 |
| stars | 30.38 | 22.95 | -24.5 % | 0.66 / 0.90 |
| wireframe | 24.61 | 18.64 | -24.3 % | 1.74 / 1.78 |
| orbit | 27.94 | 21.17 | -24.2 % | 0.75 / 1.08 |
| pipes | 23.82 | 18.97 | -20.4 % | 1.79 / 1.64 |
| aurora | 34.08 | 27.83 | -18.3 % | 1.25 / 1.35 |
| torus | 35.69 | 34.64 | -2.9 % | 1.08 / 1.46 |

Summary: median 32.88 → 22.95 % (-30.2 %);
mean 32.32 → 22.90 % (-29.2 %);
per-mode median -28.9 %, mean -28.9 %.
Modes at ≥30 % reduction: 10/25; ≥25 %: 19/25.

Non-animated reference rows in the same A/B run: artwork disabled
2.49 → 2.39 %, static artwork 2.79 →
2.29 %. Those are the cost of an idle browser window and are
not affected by the renderer; the small difference is run noise.

### 3.2 Low-power preset (current release binary)

Each mode configured with `performance = "low_power"` (frame cap 6 fps,
render scale 0.5, adaptive). "Old" and "Balanced" are the same-conditions
A/B columns from §3.1 for the same modes.

| Mode | Old % | Balanced % | Low-power % | vs old | vs balanced | Load |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| horizon | 34.35 | 24.15 | 13.85 | -59.7 % | -42.7 % | 0.52 |
| stars | 30.38 | 22.95 | 15.18 | -50.0 % | -33.9 % | 0.55 |
| matrix | 36.27 | 20.23 | 11.26 | -69.0 % | -44.3 % | 1.06 |
| torus | 35.69 | 34.64 | 20.12 | -43.6 % | -41.9 % | 1.28 |
| waves | 35.44 | 22.94 | 14.58 | -58.9 % | -36.4 % | 1.08 |
| terrain | 36.55 | 26.21 | 16.14 | -55.8 % | -38.4 % | 1.85 |
| aurora | 34.08 | 27.83 | 19.52 | -42.7 % | -29.9 % | 1.52 |
| moire | 39.58 | 23.75 | 14.57 | -63.2 % | -38.7 % | 1.47 |
| ocean | 31.83 | 23.32 | 14.15 | -55.5 % | -39.3 % | 1.29 |
| city | 32.88 | 24.11 | 15.35 | -53.3 % | -36.3 % | 1.00 |
| pipes | 23.82 | 18.97 | 13.85 | -41.9 % | -27.0 % | 1.07 |
| aquarium | 34.93 | 23.64 | 14.25 | -59.2 % | -39.7 % | 0.92 |

Across the 12 modes: low-power CPU is 14.57 % of one core median
(mean 15.23 %), a reduction of -55.7 % median
(mean -54.4 %, range -41.9 % to -69.0 %)
against the old renderer. This is the preset that delivers the 30–50 %
target with room to spare, at the cost of half-resolution artwork
(pixelated) and at most 6 frames per second.

The **custom** preset (`performance = "custom"`, `render_scale` between
0.5 and 1.0, user-set `fps`) was sampled in an earlier iteration: ocean at
render scale 0.5 with 12 fps measured 24.12 % against 25.20 % for balanced —
about −4 % for halving the resolution at the same frame rate, i.e.
frame rate is the dominant lever and resolution scaling alone buys little.
That is why the low-power preset combines both and why `render_scale` is
exposed as a manual control rather than presented as a big win.

### 3.3 Historical baseline

Before any Phase 4 change, the old release binary was measured with the
same harness under higher machine load (load average 2.64–4.57):
animated modes median 37.45 %, mean 36.82 %, minimum
25.84 % (pipes), maximum 51.17 % (moire); artwork disabled 2.78 %, static
3.08 %. Those absolute numbers are not comparable with §3.1 (different
load and a different binary), so the A/B above is the comparison of record.
For orientation, old / A/B-old per mode:

| Mode | Before (load 2.6–4.6) | A/B old runtime (load 0.5–1.9) |
| --- | ---: | ---: |
| horizon | 37.83 | 34.35 |
| radar | 32.39 | 27.50 |
| stars | 34.05 | 30.38 |
| matrix | 37.05 | 36.27 |
| hyperspace | 26.54 | 26.72 |
| torus | 44.53 | 35.69 |
| waves | 38.67 | 35.44 |
| terrain | 42.15 | 36.55 |
| vortex | 39.64 | 36.47 |
| rain | 40.39 | 36.45 |
| fire | 31.00 | 29.20 |
| plasma | 42.25 | 35.44 |
| life | 35.52 | 30.18 |
| glitch | 41.81 | 37.00 |
| orbit | 30.43 | 27.94 |
| fractal | 36.14 | 32.20 |
| tunnel | 34.54 | 28.99 |
| aurora | 39.70 | 34.08 |
| moire | 51.17 | 39.58 |
| wireframe | 28.44 | 24.61 |
| sphere | 35.90 | 29.49 |
| ocean | 37.45 | 31.83 |
| city | 38.54 | 32.88 |
| pipes | 25.84 | 23.82 |
| aquarium | 38.58 | 34.93 |

### 3.4 What each step bought (iteration record)

Measurements taken during development on a handful of representative modes
(horizon, ocean, torus, moire, matrix, pipes), old release binary vs the
build of the moment; loads differ between rows, so read these as direction,
not exact deltas:

1. **Glyph-tile renderer only** (no per-cell text drawing; tiles cached per
   glyph/colour/size; framebuffer written as 32-bit words): horizon 33.79,
   matrix 27.29, torus 35.48, moire 35.09, ocean 35.02 (load ~2.9–3.3).
2. **Plus DOM/allocation cleanup** (cached palette/ramp/stage size, readout
   written only when it changes, no per-frame `Math.hypot` in hot loops,
   torus ray-march SDF hoisted and loop inlined): horizon 30.25, ocean
   30.33, matrix 22.76, pipes 22.57, moire 31.41 (load ~2.5–2.8); torus
   needed one more fix (its `sdf` closure was rebuilt every frame) and then
   settled at 34.4–35.8 under the same conditions.
3. **Alternative low-power attempts that were rejected:** drawing into an
   offscreen buffer and scaling it with `drawImage` made **torus slower**
   (44.07 low-power vs 34.35 balanced in one run), and an early low-power
   sample of torus after the maths fixes was still 22.92–40.63 depending on
   implementation. The offscreen path was dropped in favour of scaling the
   canvas backing store itself (CSS upscales with `image-rendering:
   pixelated`), after which torus low-power measured 21.82–22.92 and ocean
   low-power 15.06 at load ~1.
4. **Adaptive frame-rate lowering** in balanced mode is why the same mode
   can measure differently across runs: when an 8-sample moving average of
   frame work exceeds half the frame interval, the interval is stretched
   one step (×0.75 → ×0.5 → ×0.35, never below 2 fps) and walked back
   after 60 calm samples. It changes smoothness, never resolution, in
   balanced mode.

### 3.5 Empty-path experiments — where the remaining CPU goes

On an earlier build the renderer's parts were disabled one at a time to see
what the cost is made of (10 s sample, load ~1–2):

| Variant | Horizon | Ocean | Torus |
| --- | ---: | ---: | ---: |
| Full frame | — | 23.9 (balanced sample in that session) | — |
| Draw everything, skip writing the canvas | 6.58 | — | 27.23 |
| Draw nothing, skip tile copies ("nocells") | — | 7.37 | — |
| Nothing drawn at all ("nodraw", blank framebuffer) | — | 7.67 | 27.59 |

Interpretation: when the framebuffer does not change, WebKitGTK can skip
the repaint and the measured cost collapses to roughly 7 % (timer +
compositor floor); the moment the pixels change, WebKit must composite the
whole canvas every frame, and that floor is most of what is left for
cheap modes like ocean and horizon. Torus stays high even with nothing
copied because computing its image (ray-marching) dominates its cost, not
the copying or compositing. This is why the next big step for torus would
have to be a cheaper torus shader (or WebGL), not more renderer plumbing.

## 4. Application-level benchmarks (current release binary)

All figures from one `bench4_app.py` session on the same display, fresh
profile per section, local fixtures only, no internet.

| Measurement | Result |
| --- | --- |
| Startup: spawn → window mapped (5 runs) | runs [141.6, 152.7, 185.2, 148.7, 142.7] ms; **median 148.7 ms** (min 141.6, max 185.2) |
| Idle CPU, artwork disabled (10 s, new tab) | **2.4 %** of one core; RSS 534.9 MB |
| Idle CPU, horizon artwork, default 12 fps (10 s) | **24.6 %**; RSS 550.8 MB |
| New tab created (Ctrl+T → new-tab title visible, 4 runs) | runs [49.4, 56.4, 48.7, 48.3] ms; median 49.0 ms |
| Switch tab (Ctrl+Tab → title changes, 7 runs) | runs [49.8, 58.7, 42.7, 59.3, 35.8, 47.3, 53.5] ms; median 49.8 ms |
| Session restore with 6 tabs (spawn → active tab's title, 3 runs) | runs [607.7, 593.5, 611.2] ms; **median 607.7 ms**; RSS 724.2 MB at that moment |
| Long run, horizon at 12 fps, 150 s | RSS 548.5 → 548.6 MB over the samples (10 s → 135 s); CPU over the last 15 s **23.4 %** |
| Hidden window (unmapped) vs visible | visible 24.62 %, **hidden 0.12 %**, after remap 24.50 % |
| Memory as site tabs are added | see below |

Memory by open tabs (RSS summed over the browser process tree; each site
tab is a separate WebKit web process; "procs" counts the processes the
script found for the row, not measured for the baseline new-tab row):

| Page added | Total RSS | Processes | Increase |
| --- | ---: | ---: | ---: |
| newtab | 551.4 MB | — | — |
| target.html | 743.6 MB | 5 | +192.2 MB |
| find.html | 940.7 MB | 6 | +197.1 MB |
| search | 1130.9 MB | 7 | +190.2 MB |
| perm-notify.html | 1327.8 MB | 8 | +196.9 MB |
| cookie.html | 1536.3 MB | 9 | +208.5 MB |

Takeaways and caveats:

- Startup is dominated by GTK/WebKit initialisation and is ~150 ms on
  this VM; the chrome UI, config load, database open and session check are
  included in that figure. Config loading and history/bookmark search were
  **not timed separately** in Phase 4 (see §6).
- A single new-tab window costs ~535–550 MB RSS here, and every additional
  site tab with its own web process adds roughly 190–210 MB. This is the
  WebKitGTK multi-process model at work; Bowser does not pool web
  processes. It is the main memory cost users will notice with many tabs.
- A restored window keeps only the active tab live: background tabs get
  their WebKit view on first activation (that is why restoring 6 tabs shows
  724 MB rather than the 1,536 MB of a window where all six were loaded
  one after another). The 608 ms restore time is to the active tab's
  title; first activation of a background tab then pays view creation and
  load, which `switch_tab_title_ms` does not cover (the switch test ran on
  already-loaded tabs).
- Hiding the window stops the artwork animation (`document.hidden` in an
  unmapped window) and CPU falls to almost zero (0.12 %; the 2.4 % disabled
  baseline was measured on a mapped window, so the difference is mostly the
  mapped window's own compositing and timers); remapping resumes it at the
  previous level. Opening a
  menu, overlay or non-new-tab page also stops the animation by design.
- RSS is flat across the 150 s run (no drift beyond ±1 MB in the samples),
  which is evidence against an artwork leak over that window, not a proof
  against slow leaks over hours; a heap-snapshot comparison was not done.

## 5. Settings and implementation

New `[artwork]` settings (validated in `src/config/mod.rs`, saved in
`config.toml`, editable in Settings → Artwork):

| Preset | `performance` | Frame-rate cap | Render scale | Adaptive |
| --- | --- | --- | --- | --- |
| Quality | `quality` | 30 fps (and the user's `fps` if lower) | 1.0 | no |
| Balanced (default) | `balanced` | 30 fps (and `fps` if lower) | 1.0 | yes |
| Low power | `low_power` | 6 fps | 0.5 | yes |
| Custom | `custom` | 30 fps (and `fps` if lower) | `render_scale` 0.5–1.0 | no |

- `artwork.fps` (1–30, unchanged) remains the user's frame-rate ceiling;
  values of 1 or less render a still frame. While animating, the effective
  rate is the smallest of `fps`, the preset's cap (30; 6 for low power)
  and, under reduced motion `slow`, 6 — never below 2. Adaptive lowering
  then multiplies it by 0.75, 0.5 or 0.35 (up to three steps; two for low
  power) and walks it back after 60 calm samples. The status line shows the
  configured `fps` and the preset name, not the adaptively lowered rate.
- `artwork.render_scale` (0.5–1.0, rounded to two decimals) is used by the
  custom preset; the browser sizes the canvas backing store to
  `css size × devicePixelRatio × scale` and lets CSS upscale it with
  `image-rendering: pixelated`, so the terminal-character look is kept.
- Reduced motion (`prefers-reduced-motion: reduce`) still overrides
  everything: pause (default policy) or slow, as configured by
  `reduced_motion`.
- Animation stops when artwork is disabled, the static mode or another page
  is active, an overlay/menu is open, the window is hidden, the effective
  speed or fps is zero, or reduced motion pauses it; on return it resumes
  from a clock advanced by real elapsed time (clamped to 0.25 s per tick),
  so a delayed frame never teleports the scene.
- What changed inside the renderer: one shared glyph-tile store per
  glyph/colour/size combination (tiles rasterised lazily into a
  `Uint32Array`, frames copy rows of tiles into a 32-bit framebuffer and
  issue a single `putImageData`); palette, brightness ramp and stage size
  cached; accent class toggled only on change; readout text written only on
  change; per-frame `Math.hypot` replaced by `artLen2`/`artLen3`
  (`Math.sqrt` of the sum of squares); torus ray-march closure hoisted out
  of the frame loop; timer scheduled against the end of frame work so slow
  frames do not accumulate drift; adaptive controller as described in §3.4.
- The settings page shows the active preset in the artwork status line and
  adds fields for the preset and render scale; both round-trip through
  config validation and are covered by unit tests and the e2e config checks
  (custom scale preserved on save; invalid values repaired to defaults).

## 6. Not measured / gaps

- Config load time and history/bookmark search time were **not timed
  separately**. Config parsing/writing and search are covered by unit
  tests, and config load is inside the startup figure, but a release-mode
  timing test with large histories (tens of thousands of rows) or search
  latency percentiles does not exist yet. Recommended for Phase 5.
- No real HiDPI display, Wayland session, multi-monitor setup, or
  hardware-accelerated WebKit was available; all rendering numbers are for
  software-rendered X11 under Xephyr. Real desktop compositors and HiDPI
  will change the compositing share (probably raise it).
- Audio/video playback load, printing and heavy page loads are not part of
  the artwork benchmark.
- The A/B binaries were built before the final UI rows and backing-store
  change, so `new-*` in §3.1 is the runtime without backing-store scaling;
  scaled presets are measured on the current release binary in §3.2.
- Heap-growth over hours and the effect of many tabs on artwork CPU were
  not measured.
- Torus remains the worst mode; an "adaptive resolution" for balanced was
  not implemented (balanced adapts frame rate only), to avoid changing the
  default look.
- Percent-of-one-core figures assume the process tree is the only load;
  system load is recorded per row but other activity on the VM cannot be
  fully excluded. The A/B interleaving is the mitigation.

## 7. Reproducing

- Artwork A/B: `/tmp/opencode/exp/bowser_old_rel` and
  `bowser_new_rel` with `PLAN='old-<mode>:<mode>:;new-<mode>:<mode>:;…'`
  and `/tmp/opencode/bench4x.py /tmp/opencode/out.json` on Xephyr `:98`
  (fresh profile per row; 4 s settle + 10 s sample of the process tree).
- Low-power preset: `/tmp/opencode/bench4x_lp.py` (same harness, current
  release binary, 12 modes with `performance = "low_power"`).
- Application level: `/tmp/opencode/bench4_app.py /tmp/opencode/out.json`
  with the release binary and local fixtures; needs `Xephyr :98` and the
  bundled xdotool build (`LD_LIBRARY_PATH=/tmp/opencode/xdo/root/usr/lib/x86_64-linux-gnu`).
- All CPU figures are `% of one core` over 10 s (artwork) or the interval
  named (application rows); RSS is the sum of `VmRSS` over the browser
  process tree.

## 8. Phase 5 (0.1.0-alpha.1)

Date: 2026-12-25. Same VM and toolchain as §1–7 (4 cores, no GPU, Debian
testing userland, Xephyr nested X, host load average 1–4 from unrelated
processes). Sections 1–7 are the Phase 4 record and are unchanged; "current
release binary" there means the Phase 4 build (`71ab9ae3…`). Everything in
this section was measured on the Phase 5 binaries: the final release binary
`target/release/bowser`, 4,995,816 bytes, sha256
`2b2597d236b9fbfeebe93ad9175b3e4e126a9804dc6ed6d556cae4cf89101eec`
(version `0.1.0-alpha.1`) for the memory run, and two artwork-only reference
builds for the CPU A/B (`bowser-p5-before-art`: old artwork script, sha256
`5917dd4d…`; `bowser-p5-new-art`: optimised script, version `0.1.0`, sha256
`3a5dfb05…`; they differ only in the embedded `app.js`). No artwork mode,
parameter, preset or look was changed.

### 8.1 Summary

- **Torus and Aurora do less work per frame with bit-for-bit identical
  output.** In Node on the embedded script (200×100 frame): Torus 18.821 →
  15.434 ms (−18.0 %), Aurora 22.432 → 7.409 ms (−67.0 %), unchanged
  control mode (horizon) 0.942 → 0.887 ms.
- **In the real browser the Torus gain is clear, the Aurora gain is not
  measurable.** Interleaved A/B of the whole process tree at the default
  12 fps: Torus median 37.24 % → 28.62 % of one core (−23 %; paired diffs
  −6.24, −8.62, −13.25 points), unchanged control mode flat (−0.5 point
  mean). Aurora: mean paired difference **+0.19 point** over 8 pairs (range
  −5.25 to +4.91) — indistinguishable from host noise. WebKit's fixed
  page-paint cost dominates Aurora's remaining JavaScript time there.
  Both optimisations are kept (same output, less JS work); no CPU claim is
  made for Aurora in the browser.
- **Memory, final binary, single window** (PSS, all processes of the
  profile): empty new-tab window **292.1 MB** (RSS 548.7 MB, 4 processes);
  one site tab 307.6 MB; five site tabs 539.4 MB; ten site tabs 800.1 MB
  (RSS 2276.8 MB, 13 processes). Each extra site tab costs roughly **+52 MB
  PSS (+189 MB RSS)** with its own WebKit web process.
- **Of the empty window, about 31 % is Bowser's own process and 69 % is
  WebKitGTK** (one web process with the new-tab page, two network
  processes). With ten site tabs WebKit accounts for about 88 % of PSS;
  Bowser's browser process stays at 90–97 MB PSS whatever the tab count.
- **Tab churn and closing tabs:** opening and closing five more pages at ten
  tabs leaves PSS unchanged (+1.1 MB); closing all site tabs returns to 4
  processes with 307.4 MB PSS (RSS 575.0 MB) — about 15 MB PSS more than a
  freshly started empty window.
- **120 s soak** with five site tabs: PSS 602.0 → 594.8 MB (RSS 1531.4 →
  1524.9 MB), flat after the first 15 s, 9 processes throughout. No growth.
- **Second window and private windows** cost about the same as the first:
  a standalone private window on the new-tab page is 301.8 MB PSS (RSS
  558.1 MB, 4 processes), one site in it 364.0 MB. Opening a private window
  next to a five-tab window adds +174.5 MB PSS (+535.7 MB RSS, 4 processes,
  one of them a second `bowser` process); a second normal instance adds
  +207.6 MB PSS (+702.7 MB RSS, 5 processes).
- **No "lightweight" claim.** An empty window is ~290 MB PSS / ~550 MB RSS
  in this environment, almost all of it WebKitGTK. See §8.6 for what is
  Bowser's and what is not.

### 8.2 What changed

**Torus** (`ART_DRAW.torus` in `src/ui/assets/app.js`). The ray march
previously stepped up to 64 samples for every cell of the grid. The torus
is centred on the origin with major radius `R` and tube radius `r`, so
every point of it — and every sample that counts as a hit (an implicit
distance within 0.008 of the surface) — lies inside the sphere of radius
`R + r`. The per-cell code now intersects the ray analytically with a
slightly larger sphere (`boundR = R + r + 0.06`), skips the march for cells
whose ray misses the sphere or leaves it before the first sample, and stops
the march once the distance travelled passes the exit point. Cells that can
hit run the same loop with the same arithmetic and the same iteration
count as before.

**Aurora** (`ART_DRAW.aurora`). Each of the three curtains' base position,
hem height and curtain height depend only on `x` (or on nothing), the
horizontal half-width and bend terms are functions of the row only, and
the streak phase splits into a row term and an `x` term. Those parts are
now evaluated once per frame, per row or per column into small
`Float64Array`s before the cell loop; the per-cell loop keeps only the
terms that mix `x` and `y`. The expressions and the order in which they are
evaluated per cell are unchanged.

Nothing else in the renderer changed: the 26 modes (25 animated), the
parameters, presets, picker, preview, balanced frame-rate adaptation,
pause-when-hidden and low-power half-resolution path are as in Phase 4.

### 8.3 Equivalence evidence

A Node harness (`/tmp/opencode/art_equiv.py`, scratch, not committed) ran
the old and new `ART_DRAW` bodies extracted from both `app.js` revisions
against a stubbed framebuffer recording glyph, ramp index, luminance and
tier for every cell, at four grid sizes, seven timestamps and non-default
parameters, and compared SHA-256 digests of the complete framebuffer:

| Mode | Digest (old = new) | Result |
| --- | --- | --- |
| torus | `fa434b8c55aad6f2…` | identical |
| aurora | `902275969900c7e7…` | identical |
| horizon (untouched control) | identical | identical |

### 8.4 JavaScript cost per frame in Node

Median of 30 calls after 8 warm-up calls, 200×100 frame, `ART_DRAW[mode](fb, t, art)`
only (no DOM, no compositing), Node v24.22.3 in the same VM
(`/tmp/opencode/art_time.py`):

| Mode | Before | After | Change |
| --- | ---: | ---: | ---: |
| torus | 18.821 ms | 15.434 ms | −18.0 % |
| aurora | 22.432 ms | 7.409 ms | −67.0 % |
| horizon (control) | 0.942 ms | 0.887 ms | −5.8 % (noise) |

This is renderer arithmetic only. The browser at 12 fps also spends time in
WebKit's canvas/text painting and compositing, which is why the in-browser
result below is smaller for Torus and invisible for Aurora.

### 8.5 In-app CPU A/B

Method (`/tmp/opencode/cpu_modes_p5.py`, scratch, not committed): fresh
profile per run on Xephyr `:97`, `[artwork] mode = "<mode>"`, `fps = 12`,
`performance = "quality"` (no adaptive frame-rate lowering, so the
renderer is the only variable), window visible and idle; 4 s settle, then
CPU time of every process carrying that profile, 8 s sample, in percent of
one core. Within each round the two binaries run back to back and the
order alternates from round to round (old first in even rounds, new first
in odd rounds); "old" and "new" are the two reference binaries above.

**Trial 1 — torus, aurora, horizon control, 3 rounds (% of one core):**

| Mode | Old runs | Old median | New runs | New median | Paired diffs (new − old) | Result |
| --- | --- | ---: | --- | ---: | --- | --- |
| torus | 36.99, 37.24, 40.62 | 37.24 | 30.75, 28.62, 27.37 | **28.62** | −6.24, −8.62, −13.25 | **−23 %**, clear (all three pairs negative) |
| horizon (control) | 29.86, 27.75, 29.12 | 29.12 | 27.48, 29.37, 28.37 | 28.37 | −2.38, +1.62, −0.75 | flat (mean −0.50) |
| aurora | 32.87, 33.86, 34.74 | 33.86 | 36.49, 33.49, 35.75 | 35.75 | +3.62, −0.37, +1.01 | no gain visible |

**Trial 2 — aurora only, 5 more rounds (% of one core):**

| Mode | Old runs | Old median | New runs | New median | Paired diffs |
| --- | --- | ---: | --- | ---: | --- |
| aurora | 31.08, 34.87, 31.87, 19.99, 19.62 | 31.08 | 35.99, 29.75, 26.62, 24.37, 17.99 | 26.62 | +4.91, −5.12, −5.25, +4.38, −1.63 |

Aurora, all 8 pairs from both trials: mean **+0.19 point**, median +0.32,
range −5.25 to +4.91. The per-round values swing by up to 15 points
between rounds of the same binary (old aurora ranges 19.62–34.87), with the
recorded host load average at 3.1–3.9 from other processes on the VM, and
the in-app artwork loop also has WebKit's fixed paint cost underneath it
(about 30 % of one core for any animated mode in this environment; the
cheap horizon control sits at ~29 %). The JavaScript saving measured in
Node (15 ms per frame at 12 fps ≈ 18 % of one core if it were on the
critical path) is therefore below what this VM can resolve in-app.

**Decision.** Keep both optimisations: they are bit-exact, strictly less
JavaScript work, and the Node harness shows the saving directly. Report
the browser-level gain as −23 % for Torus and **not measurable** for
Aurora. Like-for-like with the Phase 4 numbers in §3 is not claimed: the
Phase 4 "balanced" figures used the adaptive preset and the earlier
binary, and the host load differs.

### 8.6 Memory

**Method** (`tools/memory_bench.py`, committed; raw data in
`artifacts/phase5-memory.json`, second corrected run, 2026-12-25T22:08:21Z,
final binary). One throw-away profile per scenario group on Xephyr `:97`,
local fixture server on `127.0.0.1` only, 3 s settle before every reading.
A process belongs to the run only if its `/proc/<pid>/environ` contains
that run's profile directory; nothing else on the machine is counted or
touched. For each process the script reads `/proc/<pid>/smaps_rollup` and
`/proc/<pid>/status`:

- **RSS** — sum of `Rss` over the profile's processes. Shared pages are
  counted once per process (shared libraries, GTK/WebKit shared memory), so
  RSS overstates the real cost and is not comparable between process
  counts.
- **PSS** — sum of `Pss`, which splits each shared page between its users.
  **This is the figure to compare.**
- **USS** — sum of `Private_Clean + Private_Dirty`: memory private to the
  process tree.
- **Swap** — sum of `Swap` (0.0 MB in every scenario).
- **Processes** are attributed by command line: `bowser` (the Rust/GTK
  browser process: window, GTK, WebKit UI-process side), `web`
  (`WebKitWebProcess`: the chrome WebView running the new-tab/artwork or
  settings page, and one per site tab) and `net` (`WebKitNetworkProcess`,
  two processes). No `WebKitGPUProcess` appeared under Xephyr without GPU.
- The **fixtures** are non-prompting local pages (`target.html`,
  `find.html`, `search`, `cookie.html`, `/opened?n=…`, `iframe-child.html`,
  `/trust`); no external site is loaded.

**Scenarios (PSS MB unless noted):**

| Scenario | Procs | RSS MB | PSS MB | USS MB | bowser PSS | web PSS | net PSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Empty window, new-tab page | 4 | 548.7 | **292.1** | 224.3 | 91.3 | 141.6 | 59.3 |
| One site tab | 4 | 574.7 | 307.6 | 236.3 | 95.3 | 150.4 | 61.9 |
| Five site tabs | 8 | 1333.8 | 539.4 | 417.6 | 89.7 | 395.0 | 54.7 |
| Ten site tabs | 13 | 2276.8 | 800.1 | 647.0 | 97.1 | 647.4 | 55.6 |
| After tab churn (still ten tabs) | 13 | 2277.9 | 801.2 | 648.1 | 97.0 | 649.1 | 55.1 |
| Back to empty after closing all tabs | 4 | 575.0 | 307.4 | 235.7 | 95.0 | 149.5 | 63.0 |
| Soak, start (five site tabs + new-tab) | 9 | 1531.4 | 602.0 | 474.5 | — | 456.5 | — |
| Soak, 120 s (five site tabs + new-tab) | 9 | 1524.9 | 594.8 | 467.3 | — | 450.5 | — |
| Second normal instance, same profile | 14 | 2226.5 | 801.3 | 640.3 | 144.0 | 555.2 | 102.1 |
| After the second window is closed | 9 | 1523.8 | 593.7 | 466.2 | 88.6 | 449.6 | 55.5 |
| Private window open next to it | 13 | 2059.5 | 768.2 | 602.4 | 144.9 | 522.2 | 101.2 |
| Private window only, new-tab page | 4 | 558.1 | 301.8 | 233.9 | 91.5 | 150.9 | 59.3 |
| Private window only, one site tab | 5 | 752.7 | 364.0 | 265.5 | 87.8 | 217.2 | 58.9 |

Scenario notes, in the order the script ran them:

1. **Empty window** — one `bowser` process, one web process (the chrome
   WebView showing the animated new-tab page) and two network processes.
2. **One site tab** — the initial tab navigated to a local page; it stays
   one web process (4 processes in total).
3. **Five, then ten site tabs** — each opened with `Ctrl+T` and navigated;
   each adds its own `WebKitWebProcess` (8 and 13 processes).
4. **Tab churn** — five more tabs opened and closed; back at ten tabs,
   PSS 800.1 → 801.2 MB, RSS 2276.8 → 2277.9 MB: no measurable residue
   from the churn.
5. **Back to empty** — tabs closed one at a time with `Ctrl+W` until the
   process count confirms only the new-tab window remains (4 processes).
   It is 15.3 MB PSS (26.3 MB RSS) above the fresh empty window: Bowser
   +3.7, web +7.9, net +3.7 MB PSS. The process count is fully restored;
   the difference is memory WebKit and the allocator keep after having had
   tabs open, not a leaked process.
6. **Soak (120 s)** — five site tabs plus the new-tab page, idle with the
   artwork animating at the default settings. Samples every 15 s: PSS 602.0
   (t=0), 595.7 (15 s), 595.5 (30 s), 595.5, 595.2, 595.2, 595.0, 594.8,
   594.8 MB (120 s); RSS 1531.4 → 1524.9 MB; web PSS 456.5 → 450.5 MB; 9
   processes at every sample. The first 15 s give back ~6 MB and the rest
   is flat within 1 MB. This is a two-minute soak, not an hours-long one.
7. **Second normal instance** — Bowser has no `Ctrl+N`; a second normal
   window is a second `bowser` process started on the same profile, and
   the script launches it that way. It brings its own browser process
   (+55.4 MB PSS), two more network processes (+46.6 MB) and two more web
   processes (+105.6 MB) = **+207.6 MB PSS / +702.7 MB RSS**, 14 processes.
   Closing it through the palette's "Close window" entry returns the
   profile to 9 processes and 593.7 MB PSS (the five-tab window).
8. **Private window** — opened with `Ctrl+Shift+N` from the five-tab
   window (13 processes: a second `bowser` process, one more web process
   for the private new-tab page, two more network processes):
   **+174.5 MB PSS / +535.7 MB RSS**. It opens on the new-tab page, so
   there is no restored session in it.
9. **Private window on its own** — a fresh `bowser --private` launch:
   301.8 MB PSS empty (4 processes) and 364.0 MB with one site tab in it
   (5 processes; the new-tab page and the site each have a web process).
   Within noise of the normal empty window (292.1 MB); private mode does
   not cost extra memory here.
10. **Cleanup** — after each group the script checks that no process with
    the profile's environment remains: 0 both times.

Every run ended with 0.0 MB swap reported. Largest single-process `VmHWM`
during the run: 230.8 MB (`bowser`), 259.5 MB (a web process), 78.4 MB (a
network process).

**Where the memory goes (share of PSS):**

| Scenario | Bowser process | WebKit web | WebKit net |
| --- | ---: | ---: | ---: |
| Empty window | 91.3 MB (31 %) | 141.6 MB (49 %) | 59.3 MB (20 %) |
| Five site tabs | 89.7 MB (17 %) | 395.0 MB (73 %) | 54.7 MB (10 %) |
| Ten site tabs | 97.1 MB (12 %) | 647.4 MB (81 %) | 55.6 MB (7 %) |
| Private window + one site | 87.8 MB (24 %) | 217.2 MB (60 %) | 58.9 MB (16 %) |

- The Bowser browser process is 90–97 MB PSS (188–224 MB RSS) at every tab
  count from zero to ten: it does not grow with tabs. Its RSS is mostly
  GTK, WebKit and shared libraries that also appear in the web processes'
  RSS — which is why the summed RSS (548.7 MB for 69.7 % WebKit memory)
  overstates the total by roughly a factor of two at the empty window.
- Going from five to ten site tabs adds 260.7 MB PSS for five tabs =
  **52.1 MB PSS per site tab** (web processes 50.5 MB each), 188.6 MB RSS
  per tab. One site tab on its own adds 15.5 MB PSS when it replaces the
  new-tab page in the same tab (empty → one site), because the tab was
  re-used; opened as an extra tab, a site is ~52 MB PSS with its own web
  process.
- **Bowser-originated vs WebKit-originated.** The Rust/GTK browser process
  is Bowser's; the web and network processes are WebKitGTK's multi-process
  model, created by WebKit as Bowser loads tabs. Bowser chooses one web
  process per site tab (the wry default: no shared process pool); it does
  not pool, suspend or discard background tabs, which is why memory grows
  linearly with open site tabs. Nothing here was tuned by discarding tabs
  or lowering the page quality.
- The new-tab artwork's own memory is inside the one `web` process at the
  empty window; it was not isolated from the rest of that process's cost.

### 8.7 Harness faults found in this phase (and fixed)

The first full run of `tools/memory_bench.py` (kept out of the repository
as `/tmp/opencode/phase5-memory-run1-flawed.json`) is **not** used for any
number above. Two faults were found in it:

1. **Permission fixtures stole keyboard focus.** The tab list included
   `perm-geo.html`, `perm-iframe.html`, `perm-dynamic.html` and
   `perm-busy.html`. When a tab with a pending permission prompt becomes
   the active tab, the prompt takes the keyboard; `Ctrl+W`, `Ctrl+T`,
   `Ctrl+L` and the rest are then ignored by design until the prompt is
   answered. In run 1 this happened after five of ten tabs had closed, so
   the "back to empty", "soak", "second window" and "private window"
   rows silently measured the same five-tab window. The tab list now uses
   only fixtures that never prompt, and each scenario records a
   precondition (`tabs_closed`, `window_opened`, `private_opened`, `via`)
   which the script verifies before recording the row.
2. **`Ctrl+N` is not a Bowser shortcut.** The script had assumed it was
   and its "second window" step therefore never opened anything in any
   run (the earlier quick trial included). The scenario now launches a
   second `bowser` process on the same profile — the supported
   multi-instance mode — and the private-window step records whether it
   was opened with `Ctrl+Shift+N` (it was) or had to be launched directly.

The corrected run is the one stored in `artifacts/phase5-memory.json`. The
scenarios that were already valid in run 1 agreed with it within 0.4–3 MB
(empty 293.6 vs 292.1 MB PSS; ten tabs 795.8 vs 800.1 MB PSS).

This is a finding about the test harness, not about the browser; the
prompt behaviour it tripped over is the intended modal keyboard handling.

### 8.8 What this section did not measure

- **Aurora's browser-level CPU saving**: present in Node, not resolvable
  in this VM (see §8.5). Torus's balanced-preset saving (which also lowers
  the frame rate) was not re-measured for Phase 5.
- **GPU / hardware-accelerated rendering**: none in this VM; the web and
  net process counts and memory will differ with a GPU process.
- **Real websites**: all memory figures use small local fixture pages
  (a few KB of HTML). Real pages with images, scripts and video will use
  more per tab; nothing here should be read as a per-site figure.
- **Long sessions**: the soak is 120 s. Hours-long growth, sleep/suspend,
  and memory pressure handling were not tested.
- **Per-tab limits / tab discarding**: not implemented, not measured.
- **Private-window memory after browsing**: only one site tab in a private
  window was measured; history/cookies are not written, the measurement is
  of memory only.
- **Run-to-run variance** was sampled by two full runs (differences within
  ~3 MB on identical scenarios); no confidence intervals are claimed.

### 8.9 Reproducing

```sh
# memory (needs an X display with no other Bowser window, xdotool, ffmpeg, internet not required)
python3 tools/memory_bench.py \
  --binary target/release/bowser --display :97 \
  --xdotool /path/to/xdotool --xdotool-lib /path/to/its/libs \
  --out artifacts/phase5-memory.json --soak-seconds 120
```

`--quick` shortens the settle and soak (30 s) for a fast check; the fixture
server is started by the script itself. The Node timing/equivalence
harness (`art_equiv.py`, `art_time.py`, `art_cmp.py`) and the CPU A/B
driver (`cpu_modes_p5.py`) are scratch tools under `/tmp/opencode` and are
not part of the repository; they read `src/ui/assets/app.js` (and the
pre-optimisation copy) directly.

## 9. Phase 5.1 (final candidate)

Measured on 2026-12-25/26 UTC (local date 2026-12-25) against the final
candidate binary `target/release/bowser`, version `0.1.0-alpha.1`,
5,009,896 bytes, sha256
`b4f467db424f8a709d501eacff7170f13c1bc96cfb43df4f0c74d485898ed5de`, on the
same development VM as §8: Debian testing x86_64, 4 cores, no GPU, a
nested Xephyr display (1400×1000, no window manager, no compositor), no
audio device, no other Bowser window running during the measurements.
Raw data: `artifacts/phase5.1-cpu.json` and
`artifacts/phase5.1-stability.json`. The scripts are
`/tmp/opencode/cpu_matrix_p51.py` (scratch; reuses the launch, process
discovery, PSS and xdotool helpers of `tools/memory_bench.py`) and
`tools/stability_bench.py` (in the repository).

### 9.1 Artwork CPU matrix

Every cell is a fresh profile with `[artwork] enabled = true`, `fps = 12`
and the stated performance preset (for `custom`, `render_scale = 0.75`),
left on the new-tab page. CPU time of **all** processes carrying the
profile (`bowser`, the WebKit network process and the WebKit web process)
was read from `/proc/<pid>/stat` over a 10 s window after a 5 s settle,
and is expressed as **percent of one core**. Single round, sequential,
settle and sample repeated once per cell; host load average 0.35–1.01.

| Preset | Torus | Aurora | Horizon | Matrix |
| --- | ---: | ---: | ---: | ---: |
| Disabled (`enabled = false`) | 2.6 % (torus config) | — | — | — |
| Static | — | — | — | 2.9 % (static config) |
| Balanced | 29.2 % | 34.0 % | 25.4 % | 22.7 % |
| Quality | 30.1 % | 34.7 % | 27.4 % | 22.9 % |
| Low-power | 17.0 % | 19.3 % | 14.2 % | 12.9 % |
| Custom (`render_scale = 0.75`) | 29.2 % | 33.7 % | 26.2 % | 21.7 % |

All 18 cells kept 4 processes alive during and after the sample
(`bowser`, network, web and one WebKit helper) and reported no early
exit.

**Observations, limited to what this run supports:**

- With artwork off, or on a static image, the idle new-tab page costs
  about 3 % of one core; the animated modes cost 13–35 % in this
  unaccelerated VM, and almost all of it is in the WebKit web process
  (9.9–30.1 %). The `bowser` process itself accounts for 4.4–5.0 % in
  animated presets and 0.9 % with Disabled/Static; the network process
  rounds to 0.0 %.
- Aurora is the most expensive mode in every rich preset and Matrix the
  cheapest; Horizon and Torus fall in between (Torus −14 % to −19 %
  against Aurora, Horizon −19 % to −27 %, Matrix −24 % to −35 %, computed
  within the same preset).
- Low-power is 43 % below Balanced on the same mode (e.g. Torus 17.0 vs
  29.2 %, Matrix 12.9 vs 22.7 %); Quality is within about 1 point of
  Balanced on every mode.
- Custom with `render_scale = 0.75` is within 1.3 points of Balanced on
  every mode — inside what a single 10 s round can resolve, so no saving
  is claimed for it here.
- These are single-round figures: differences of 1–2 points between
  adjacent cells (Balanced vs Quality, Custom vs Balanced) should not be
  read as effects. No GPU process existed; with hardware acceleration the
  split between processes will differ.

### 9.2 Thirty-minute stability soak

`tools/stability_bench.py --seconds 1800 --sample-seconds 30` ran one
normal window on a fresh profile with the default configuration (artwork
on, session restore on) on display `:98`. The first 10 minutes are the
active phase: repeated navigation across the local fixture pages, new
tabs and tab closes, a private window every three minutes (navigated,
then closed), the settings page every five minutes (in a tab, then
closed). The remaining 20 minutes are idle except for one navigation
probe every two minutes. The window is then asked to close the way a
window manager does and the script records whether every process exited
and whether the session was written.

| Measure | Active phase (0–10 min) | Idle phase (10–30 min) |
| --- | --- | --- |
| Samples | 20 regular samples (every 30 s) | 40 regular samples + end-of-soak + after-close |
| PSS, median | 383.7 MB | 438.6 MB |
| PSS, range | 358–457 MB once loaded (the t = 0 sample is 40.8 MB before the window appears) | 396.0–441.3 MB |
| PSS, first half → second half (median) | 361.9 → 439.9 MB | 438.7 → 438.6 MB |
| Open file descriptors (all processes) | 189–237 after startup (25 at t = 0) | 236–237 (median 236) |
| Processes | 2 at t = 0, then 5–6 | 6 throughout |
| CPU, median | 26.1 % of one core | 0.1 % (the first probe at the phase boundary sampled 21.8 %; the nine later probes 1.6–2.1 %) |
| History rows in `bowser.db` | 9 → about 230 | 230 → 239 |

- **Workload performed:** 153 navigations, 77 new tabs, 76 tab closes,
  4 private windows, 2 settings tabs and 10 idle navigation probes = 246
  recorded actions. **245 succeeded.** One `navigate` step at t ≈ 416 s
  did not see the expected window title within the 12 s wait (recorded
  as 13,024 ms, `ok: false`); the bench carried on, the next actions and
  every later step succeeded, no process exited and the window stayed
  usable. Whether the typed URL was lost or the fixture simply took
  longer than 12 s was not captured, and the 30-minute run was not
  repeated.
- **Responsiveness:** the 243 recorded successful actions with timing had a
  median of 1,101 ms, minimum 942 ms and maximum 2,031 ms from starting
  the synthetic key/typing step to the expected title. This includes the
  scripted typing delay and title polling granularity, so it is an
  upper-bound style end-to-end figure, not a page-load time.
- **Active-phase memory** rose with the number of open tabs and
  accumulated history (the workload deliberately oscillates between one
  and several tabs; a sample with one fewer web process shows 378 MB PSS
  and 5 processes); it is not a flat line because the workload is not
  flat.
- **Idle-phase memory** was flat: the median of the first half and the
  second half of the idle phase differ by 0.1 MB, and the last regular
  sample (t = 1782 s) was 438.3 MB PSS, 973.9 MB RSS, 324.5 MB USS, 236
  file descriptors, 6 processes. At that point the per-group PSS was:
  `bowser` 94.8 MB (1 process), network 58.1 MB (2 processes), web
  285.4 MB (3 processes).
- **Close:** after the normal window-close request, all processes of the
  profile had exited after 1.3 s, `leftover_pids` was empty,
  `session.json` was written (348 bytes) and `bowser.db` held 239
  history rows. Nothing was left behind.

### 9.3 What was not measured in Phase 5.1

- **Longer than 30 minutes**, sleep/suspend resume, memory pressure and
  tab discarding (none exists).
- **Real websites**, images, video or WebGL; all figures are small local
  fixture pages. The memory of a loaded real site is higher and not
  quantified here.
- **Hardware rendering / GPU process**, Wayland, compositors, other
  architectures.
- **The adaptive lowering of the `balanced` preset** (whether it
  actually lowers artwork cost in the app); the balanced numbers above
  are what this VM ran, without observing the lowering itself.
- **Repeat rounds / variance** for the CPU matrix: one round per cell, so
  only differences larger than a few points of one core are meaningful.
- **Phase 5 comparisons on this binary:** the Phase 5 memory figures
  (§8) were measured on the earlier Phase 5 binary; Phase 5.1 did not
  re-run the full memory scenario set, so the 438 MB steady-state here
  (six processes with session restore, default config, after a busy
  phase) is not directly comparable with the 292 MB empty-window figure.