# Verification history — Phases 1 to 5

> Historical record from before the rename to **Altrum Browser**. The original
> Bowser names, paths and measurements identify the builds that were tested.

This file preserves the verification record that was kept in the README
up to the end of Phase 3.1, followed by the Phase 4 and Phase 5 records.
Every section is a record of the tree as it was at that phase: the numbers,
test counts and "not verified" items describe that build, not the current
one. Phase 4 was recorded in
[ARCHITECTURE.md](ARCHITECTURE.md#17-phase-4-verification-results); the
Phase 5 record (final alpha binary `0.1.0-alpha.1`) is at the end of this
file. The current assessment is in
[ALPHA-READINESS.md](ALPHA-READINESS.md), with measurements and test detail
in [PERFORMANCE.md](PERFORMANCE.md), [SECURITY-AUDIT.md](SECURITY-AUDIT.md),
[COMPATIBILITY.md](COMPATIBILITY.md) and [DEPENDENCIES.md](DEPENDENCIES.md).

## Verification record as of Phase 3.1

Environment: Debian testing/unstable userland, X11 (Cinnamon/Muffin on a
1280×1024 screen; the e2e suite also ran on a nested Xephyr display with no
window manager), single display, 4 CPU cores, WebKitGTK 2.54.5, GTK 3.24.49.
The VM has no GPU acceleration. Rust 1.100.1 was used for the builds; MSRV
1.92 was checked separately.

- **Automated (release and debug built with `--locked`):**
  - `cargo fmt --all -- --check` clean; `cargo clippy --all-targets
    --all-features -- -D warnings` clean; `cargo build --locked` and `cargo
    build --release --locked` succeed.
  - `cargo test --locked`: **181 passed, 0 failed** — the original 79 tests,
    18 Phase 1.2 tests (find request ids, resets and pending cap; session
    lock, unique temporary files, backup naming, version-before-deserialize
    and active-tab remap; process-termination reason mapping and find queue
    reset), 54 Phase 2 tests, 24 Phase 3 tests and 6 Phase 3.1 tests, counted
    per module: app 14 (11 keybinding registry tests, 2 app tests and 1
    private-export guard test), artwork 4, blocking 8, bookmarks 7,
    browser 12 (3 controls, 9 browser), commands 4, config 14, consent 6,
    downloads 10, find 15, history 7, internal 2, navigation 12, privacy 5,
    storage 21, store 21, tabs 16, ui 3. The Phase 2 tests cover:
    - store: schema creation/version/permissions, an empty version-0 file
      initialised as v1, a foreign database at the path left untouched, a
      directory at the database path, corrupt file moved aside and replaced,
      newer schema left byte-for-byte untouched, history visit merging/
      credential stripping/search/delete/clear/retention, scoped queries
      sharing the URL space, title refresh, bookmarks CRUD/dedupe/search/
      limits, transactional import skipping existing URLs, download lifecycle
      persistence and interrupted-row recovery, graceful degradation of
      corrupted rows/unknown states, two connections sharing one database,
      and the rollback-journal lock regression after folder listing and
      another connection closing;
    - config: defaults round-trip, invalid TOML falling back, bad values
      replaced with defaults, `[history]`/`[downloads]` validation,
      non-local suggestions rejected, duplicate and custom search engines,
      all-or-nothing `SettingsPatch`, keybinding strings/arrays/unknown
      actions, canonical TOML round-trips (default, built-in and custom),
      and `save_to` permissions;
    - bookmarks: URL validation and title filling, folder normalisation, tag
      lowercasing/dedupe/bounds, HTML entity decoding, Netscape round-trip,
      tolerant parser on garbage and foreign markup/non-web links;
    - downloads: path traversal and forbidden characters, device/reserved
      names, length cap keeping the extension, URL-decoded names, numeric
      suffix for extension-less collisions, existing files and dangling
      symlinks never overwritten, `~` expansion, origin formatting, state
      round-trips;
    - commands: representative commands parse, unknown/malformed/oversized
      commands rejected; plus keybinding parsing/defaults/conflicts/
      overrides/disablement, internal-page URL matching, omnibox ranking and
      dedup inputs, palette availability, and the saturated-find-queue reset.
    Every test uses temporary directories only.
    - **Phase 3 tests (24 new; two existing store tests updated for schema
      2):**
      - store: the fresh database has schema version 2 with the `instances`
        and `permissions` tables and `downloads.owner` (existing test
        updated); a real v1 database with a history row, a bookmark, a
        finished download and an in-flight row migrates in place to v2,
        preserving every row, giving the old download an empty owner and
        sweeping the unowned in-flight row to `interrupted`; download
        ownership keeps a live instance's active rows and marks dead-owner
        rows interrupted; permission decisions are stored, replaced, deleted
        and cleared; `bowser_fold` makes history and bookmark search fold
        non-ASCII case (`STRAẞE` → "Straße", Cyrillic, Turkish
        `İstanbul`, Greek);
      - consent: every category defaults off and blocks transmission,
        categories are independent and still answer "transmission
        unavailable", status text is meaningful, a diagnostic report is
        scrubbed and round-trips locally, file names reject traversal, and
        the network log is bounded and never stores queries or full URLs;
      - blocking: defaults are active `standard` with valid WebKit JSON,
        presets validate, `strict` adds social, `custom` honours the
        individual toggles, exceptions normalise and match subdomains only,
        rules use host boundaries and contain no disjunction or escape, and
        status reports limits honestly;
      - artwork: 20 distinct modes with `horizon`, `radar`, `stars` and
        `static` kept, the 16 parameters reject unknown keys and
        out-of-range values, presets are valid and a random mode is animated
        and differs from the current one;
      - browser controls: permission labels cover all eight kinds, site
        names match hosts and subdomains only, and the GPC/DNT script is
        absent unless requested;
      - commands: the privacy, permission and export commands parse.
    - **Phase 3.1 tests (6 new; two Phase 3 tests rewritten for the 26-mode
      catalog and its parameter table):**
      - store: an "allow" row remembered by one connection and then deleted
        through a second connection is seen as gone on the very next
        `get_permission` call from the first — the database half of
        cross-instance revocation (the e2e suite checks the browser half);
      - artwork: 26 distinct modes with every earlier id kept, no empty
        category, every parameter with sane bounds and a default inside them,
        specific in-range and out-of-range values for the new modes'
        parameters (`pipes.count`, `pipes.turns`, `aquarium.fish`,
        `wireframe.solids`, `sphere.count`, `ocean.swell`, `city.height`, …),
        `static` has no parameters, and the parameters that count whole
        things (pipes, fish, solids, spheres) declare `step = 1`; unknown
        keys, wrong mode prefixes, non-finite values and out-of-range values
        are rejected; presets are valid and a random mode is animated and
        differs from the current one;
      - config: the new controls default to `intensity = 1.0`,
        `accent_color = ""`, `reduced_motion = "pause"`; a patch with
        out-of-range intensity, NaN, a malformed colour or an unknown
        reduced-motion policy is rejected as a whole (nothing changes); a
        valid patch (`intensity = 0.4`, `#ABCDEF` → `#abcdef`,
        `" SLOW "` → `"slow"`) saves and round-trips through TOML; TOML with
        out-of-range intensity, a bad colour and a bad policy keeps the
        defaults and produces three warnings; a config written before
        Phase 3.1 loads with the new defaults and no warnings;
      - blocking: every bundled host is a plain lower-case host name, no host
        is listed twice across categories or already covered by a broader
        rule in its own category, each category carries at least 12 hosts,
        and the generated rule counts match;
      - app: exporting the permissions of a private window is refused until
        explicitly confirmed, the refusal names the persistent file it would
        create and says "persistent file" and "private window"; normal
        windows and a confirmed private export are not refused.
  - `cargo +1.92 check --locked --all-targets` with rustc 1.92.0 succeeds
    (re-checked for the Phase 3 tree), matching `rust-version = "1.92"`.
  - `node --check src/ui/assets/app.js`, `sh -n run.sh`, `bash -n
    tests/e2e/run.sh` and `python3 -m py_compile tests/e2e/server.py` pass.
  - **Not run:** the GitHub Actions workflow itself — there is no runner
    access from this workspace, so only the same commands were run locally.
- **End-to-end suite (`tests/e2e/run.sh`, release binary, local fixtures
  only):** **318 checks passed, 0 failed** for the final Phase 3.1 binary on
  a nested Xephyr display (1400×1000, no window manager); the log was kept
  outside the repository (`/tmp/opencode/e2e_p31_run6.log`). Phase 3's own
  record was 250 checks passed, and the Phase 1 version of the suite also
  ran with `DISPLAY` unset (the script started its own nested server). The
  final run covers the 59 Phase 1 checks — 302 redirect and the final URL in the session; the trust probe
  (`ipc`/`recv`/`wry`/`webkit`/`webkit_message_handlers` undefined, `fetch`
  of `browser://` and `file://` blocked, `browser://` iframe never loads);
  pop-ups (real click, eight `window.open` calls → exactly three tabs, no
  native window, closing them leaves chrome + one site web process); refused
  self-signed TLS (document never commits, failed URL remembered, chrome
  process alive); site-process crash (noticed, no auto-reload for 1.5 s, title
  kept, `Ctrl+R` starts a new process and reloads); session version, `600`/
  `700` modes, no temporary leftovers, lock file present; restore across
  restart; second instance on the same profile browsing normally while its
  tab never reaches the session file, the lock holder's tab surviving its
  shutdown; newer-version session byte-for-byte untouched with no backup
  rename; malformed session moved to `session.json.invalid` and a second one
  to `session.json.invalid.1` with the first backup preserved — and the 101
  Phase 2 checks listed under [End-to-end checks](MANUAL.md#end-to-end-checks): store
  schema/version/modes, history recording/merging/TLS exclusion/credential
  stripping, internal pages, bookmark editor/export/import, palette and
  config persistence, invalid-config non-rewrite, keybinding overrides and
  conflicts, downloads (complete, collision rename, traversal, truncated,
  cancel), corrupt-database recovery, newer-database refusal, retention and
  opt-out, two instances sharing the store, and omnibox suggestion order and
  actions — and the 90 Phase 3 checks listed under
  [End-to-end checks](MANUAL.md#end-to-end-checks): store v2 and the in-place v1→v2
  migration, consent/artwork persistence, the permission prompt (keyboard
  and mouse, always-allow/always-deny per origin, global block, revoke), the
  private window (separate non-instance process, fresh cookie, no history or
  session row, ephemeral download row, process ends on close), clear-on-exit,
  download ownership (a second instance does not interrupt a live download,
  the same URL downloaded twice, three concurrent files, orphan recovery),
  and the default settings. The clean Phase 3 release run took about 7
  minutes; its log was kept outside the repository
  (`/tmp/opencode/live3/e2e_p3_final3.log`).
- **Phase 3.1 end-to-end checks (part of the 318 above):** the 68 checks
  listed under [End-to-end checks](MANUAL.md#end-to-end-checks) — artwork controls and
  parameters kept on save, invalid artwork values left on disk until a save
  and then repaired, shuffle-on-launch, all 26 modes starting in their own
  profile, cross-instance permission revocation in both directions,
  unanswered prompts withdrawn by navigation, and embedded-frame denial. The
  run took about 8 minutes. One earlier development run of the same section
  (run 4) had three history checks fail while the machine was heavily loaded
  (load average ≈6) and other builds were running; they passed again in two
  full reruns (runs 5 and 6) and in an isolated re-run of the same
  navigation sequence (visit count 3, two rows, no https row), so they are
  recorded as an environment-sensitive timing flake of that run, not as an
  assumed pass.
- **Live checks driven with xdotool/xwd screenshots (release and debug):**
  - New-tab page, prompt, hints and ASCII artwork in `horizon`, `radar`,
    `stars` and `static` modes; static-frame pixel parity between the old
    DOM renderer and the canvas renderer; resize (1000×700 window → 123×30
    grid, 1280×852 → 156×39); themes; config warnings; `restore_session =
    false`.
  - HTTP navigation with host:port, redirects (302 and 301→302 chains),
    fragment links, `history.pushState`, back/forward; a refused/restricted
    port shows a `could not load …` notice, the engine error page, and no
    stuck spinner.
  - Real HTTPS (`example.com` → `tls`, title "Example Domain"); a self-signed
    HTTPS host → `tls!`, refusal notice and error page, real page never
    loaded, `tls!` still shown after restart, and no bypass option exists.
  - Credentials in a URL: the omnibox shows the address without `user:pass`,
    `Ctrl+L` reveals the full URL, and `session.json` contains no credentials.
  - Trust boundary: in a site page `window.ipc`, `window.__bowserReceive`,
    `window.wry` and `window.webkit` are `undefined`; `fetch` of
    `browser://newtab/app.js` and `file:///etc/hostname` fail; a link or
    iframe to `browser://` is blocked with a notice.
  - Schemes from a page: top-level `data:` and `mailto:` blocked with a
    notice; `window.open` of `file:`/`data:` blocked with a new-window notice;
    plain `file:` links are refused by WebKit with no notice; tab count
    unchanged.
  - Frames: child frames and `srcdoc` render; a `data:` subframe is blocked
    with a notice; child-frame title updates do not overwrite the main title;
    a link targeting a named frame loads inside that frame only.
  - Pop-ups: a page calling `window.open` 8 times produced 3 tabs and 5
    "opening tabs too quickly" notices.
  - Permissions: audio capture rejected (`NotAllowedError`),
    `Notification.requestPermission()` → `"denied"`. Cookies set by a page
    persist across restarts under `webkit/sites`.
  - Find: case-insensitive counts with highlights (4 on the test page);
    `searching…` while a 160,000-match page is counted, then `10,000+ matches`;
    rapid typing coalesces; `Enter` runs the next match on the current query;
    stale results from an earlier query, earlier page, closed-and-reopened
    strip or earlier tab visit are discarded (request ids are process-wide and
    never reused); `Esc` and tab switching clear the overlay and highlights;
    `Ctrl+F` on an open strip re-selects the query. With the find strip open on
    a tab whose web process was killed and then reloaded with `Ctrl+R`, the
    strip returns to `searching…` and then re-runs the query on the new page.
  - Session: tab order, pinned state, active tab, URLs, titles and zoom
    (90 % / 125 %) survive `[×]` close and relaunch; a file that is truncated,
    malformed, oversized (9.4 MB) or non-object is moved aside with its bytes
    intact and Bowser starts fresh; repeated bad files get `.invalid.1` etc.
    without overwriting the earlier backup; a newer-version file is reported
    and left byte-identical through navigation, debounced saves and close;
    two instances on one profile: the second runs read-only and never touches
    the session, the first keeps saving and its tab survives shutdown. First-
    run files/directories have the documented modes.
  - Crash: killing the site's WebKitWebProcess leaves chrome, URL and title
    intact, clears the spinner, shows `page process crashed — press Ctrl+R to
    reload this tab`, does not reload by itself, and `Ctrl+R` brings up a new
    site web process.
  - Window management: `[□]` maximize/restore (including double-click on the
    strip fill), dragging, edge/corner grips, narrow-width layout,
    `BOWSER_NATIVE_DECORATIONS=1`, and clean exit via `[×]`.
  - `run.sh`: touching `src/main.rs` made it print `sources are newer than
    target/release/bowser - rebuilding...`, rebuild with `--locked` and launch
    the fresh release binary; `BOWSER_REBUILD=1` forces the same path.
- **Phase 2 live checks (release build, nested Xephyr 1280×1024):** the 101
  Phase 2 e2e checks above are the primary record. Separate interactive
  probes with xdotool/xwd were used during development and found or confirmed:
  - **The WAL failure.** On a seeded profile, WAL mode plus a GTK file-chooser
    listing of the data directory plus an external SQLite connection opening
    and closing the database left later Bowser writes invisible to an
    independent connection (Bowser was writing into an unlinked WAL). After
    switching to `journal_mode = DELETE`, the regression test passes and no
    `-wal`/`-shm` files are left; this is why the database is not in WAL mode.
  - **TLS failures and history.** A self-signed HTTPS page refused by WebKit
    never adds a history row, and the stale finish event of that tab does not
    record one either; navigating away and visiting normal pages records
    them, and the refused URL is not revisited on reload.
  - **Downloads.** With `ask = true` the native "Save download" chooser opens
    pre-filled with the sanitised name and configured directory, and
    dismissing it records `cancelled` / `cancelled by user`. An unwritable
    destination is recorded as `failed` with `cannot use download folder …`.
    `[open]` and `[folder]` dispatch the system handler (`xdg-open` on the
    file or its directory) only when pressed; the resulting desktop action
    itself was not observable in the bare X session. "Clear finished
    downloads" removes every non-active row. A row left `downloading` by a
    killed process becomes `interrupted` at the next launch, keeping its path
    and reason.
  - **Settings and keybindings in the page.** Changing the theme applies to
    the live window and is persisted; an out-of-range font size is refused
    with a notice and nothing is written; `[restore all settings]` resets
    non-keybinding settings and keeps keybindings; setting a chord from the
    page updates help, menu and palette labels at once; a conflicting chord
    is rejected ("shortcut not changed: … is already used by …"); clearing
    the field disables the action; `F1` help reflects the configured chords.
  - **Palette.** Fuzzy filtering by keyword and category, category headers,
    shortcut labels, `Enter` execution and omission of unavailable entries on
    internal pages.
  - **50,000-row history and omnibox.** With 50,000 seeded rows,
    `retention_days = 0` and `artwork.mode = "static"`, `Ctrl+H` renders the
    history page with 300 rows ("showing the most recent 300 — search to
    narrow…") while search still finds older rows; typing `cobalt pigments`
    in the omnibox shows `[search · DuckDuckGo]` followed by eight `[history]`
    rows, newest first.
  - **Retention on seed data.** Seeded rows dated 2023 were removed at launch
    under the default `retention_days = 90` (expected pruning; perf profiles
    therefore set `retention_days = 0`).
- **Phase 3 live checks (debug build, nested Xephyr 1280×1024, throw-away
  profiles; the 90 e2e checks above are the primary record):** separate
  xdotool/xwd sessions during development confirmed:
  - **Consent and diagnostics.** Turning one category on saves it to
    `config.toml` and the row shows "transmission unavailable"; turn it off
    and it shows "disabled"; `[disable all optional data sharing]` switches
    all six off at once. `[generate diagnostic report]` writes
    `diagnostics/diagnostic-<unix-seconds>.json` (directory `0700`, file
    `0600`) with no URL, query, path or identifier in it; the armed delete
    removes it and the two-step "clear all diagnostics" empties the folder.
    Exports of history (`.json`), bookmarks (`.html`), settings
    (`.toml`), permissions (`.json`) and diagnostics (`.json`) land in
    `exports/`; the diagnostics export carries the line "Nothing here was
    transmitted by Bowser." The outbound section listed the session's
    top-level navigations and submitted searches by origin only, with its
    note about what the log cannot see, and its clear button emptied it.
  - **Permission prompt and settings list.** A notification request from the
    `127.0.0.1` fixture opened the prompt focused on `[deny]`; `Tab` and
    `Shift+Tab` moved through the four answers and `Enter` chose one. A
    keyboard-activated answer produced exactly one `notify=…` report from
    the page (no double answer after the keyup handling was added), and
    "always allow" wrote one row for `http://127.0.0.1:18112|notifications`.
    The settings page listed the stored decision; `[revoke]` removed the
    row and the next request prompted again.
  - **Cookies, storage and blocking.** The cookies-and-storage section listed
    the hosts WebKitGTK reported together with their data kinds; the armed
    per-site delete removed that host's data, and `[clear cookies]` cleared
    the cookie manager. Content blocking showed "39 local rules compiled ·
    preset strict" on `strict`; switching to `custom` and unticking
    categories moved the compiled count 27 → 21 → 12, and an exception host
    survived a restart through `config.toml`. The launch log printed
    WebKitGTK's "hyperlink auditing is deprecated and does nothing" warning
    when that setting was applied.
  - **Artwork picker (the Phase 3 picker; rebuilt in Phase 3.1, see below).**
    Twenty cards with static previews, descriptions and
    a `[x]` marker on the selected mode; choosing a card changed the mode
    and persisted it; the larger live preview animated only while the
    settings page was showing. `[shuffle random mode]` saved a different
    animated mode (`glitch` in the observed run), the mode-specific
    parameter row appeared, the four presets applied, and the two-step reset
    restored the defaults. Screenshots from these runs are kept in the
    repository under `artifacts/`: `phase3-artwork-picker.png`,
    `phase3-consent-centre.png`, `phase3-permission-prompt.png` and
    `phase3-content-blocking.png`.
- **Phase 3.1 live checks (interactive: xdotool input, X screenshots and
  pixel probes against the real binary on the nested Xephyr display;
  throw-away profiles):**
  - **Picker and live preview (release build probe).** With the picker open,
    the static thumbnails did not change between frames 1.1 s apart
    (standard deviation 0.000), the live preview canvas did (mean absolute
    difference standard deviation 5.284; 9.03 % of pixels changed over
    1.1 s), and only the selected preview animated. Category chips and
    search filtered the grid ("oc" → 2 cards, "ocean" → 1 card; the "3D
    forms" chip showed 4 of 26 modes). Selecting the Ocean card showed
    "Ocean — Landscapes" in the preview panel; entering 1.5 in its `swell`
    field wrote `"ocean.swell" = 1.5` to `[artwork.params]`, and
    `[reset Ocean parameters]` removed it so the default 1.0 was shown and
    saved again.
  - **Every mode seen in a real window.** All 26 modes were started in a real
    Bowser window on the nested display, captured at two moments to confirm
    motion, and inspected one by one against their descriptions and the
    reference techniques; first drafts that looked weak were rewritten (six
    rework batches plus a sphere-lighting pass). Captures are in
    `artifacts/phase3.1-artwork-contact-sheet.png`, the picker and the live
    preview in `artifacts/phase3.1-artwork-picker.png` and
    `artifacts/phase3.1-artwork-live-preview.png`. Frame-to-frame mean
    absolute differences over 0.6 s confirmed that every animated mode
    moves; `static` showed no change.
  - **Window sizes and densities.** The same modes were captured at 900×700
    (comfortable), 1280×820 (roomy and compact) and small/compact, showing
    the grid adapting to the stage (torus 108×30 cells at 900×700, ocean
    153×36 and aquarium 153×38 at 1280×820, city 108×30 at 900×700 compact):
    `artifacts/phase3.1-artwork-layouts.png`. The artwork was not stretched
    or clipped at any of these sizes.
  - **Private permission export (real private window).** In a private window
    on `browser://settings/` the advanced section states that the window's
    permission decisions live only in memory and names the file a confirmed
    export writes. One click on `[permission decisions]` turned the button
    into the highlighted `[confirm: write private permission decisions to a
    persistent file]` and wrote nothing (no exports directory existed). A
    second click within the confirmation window wrote
    `permissions-<timestamp>.json` (mode `0600`, 378 bytes) containing
    `"privateWindow": true`, the private-window note and the empty
    `permissions` list of that session; the status line announced the export
    and the button returned to its normal label. One further click only
    re-armed the confirmation; no second file was written. That last detail
    came from this check: the button used to keep its amber confirm label
    after an export because `clearConfirm()` reset the state without
    refreshing the labels; it now refreshes them, and the flow was re-run
    against the rebuilt debug binary with the same result. The release
    binary's guard is covered by its unit test.
- **Measurements (release build, 4-core VM without GPU acceleration; the VM
  is noisy, so paired or relative numbers are more reliable than single
  samples):**
  - Window mapped after process start: 186–221 ms on a fresh profile (3 runs);
    189–221 ms restoring a 5-tab session (3 runs). Time until the page has
    painted was not measured separately.
  - New-tab artwork CPU: paired old/new renderer horizon 28.84 % → 14.67 %,
    radar 22.87 % → 15.80 %, stars 27.60 % → 15.41 %, static 0.99 % → 0.99 %;
    baseline absolute figures before the change 44.4–45.3 % animated and
    2.15 % frozen (different day, higher load); current build re-sample
    15.7–19.5 %. Not visible (site tab, overlay, minimized): 0.00–0.25 %;
    back on the new tab: animated again.
  - Fresh new-tab window: 510–520 MB total RSS before this pass, 540–545 MB
    in a re-measure of the current build, across bowser, the chrome
    WebKitWebProcess and two WebKitNetworkProcesses (~180 MB main, ~225–230 MB
    chrome web process, ~66 MB per network process).
  - After loading `example.com` in one tab (new-tab no longer shown): ~734 MB
    total RSS with 2 WebKitWebProcesses; idle CPU after the page settles was
    about 0 % (1 CPU tick in 5 s).
  - 6 tabs (5 sites: example.com, find.html, a 668 KB 160,000-match page,
    other.html, self-signed TLS page) plus a new tab: ~1.5 GB total RSS across
    the main process, 6 WebKitWebProcesses and 2 WebKitNetworkProcesses; a
    loaded site tab's web process measured ~188–190 MB.
  - Closing loaded site tabs one at a time: total RSS 1091 MB → 902 → 714 →
    528 MB, with the corresponding web processes exiting on each close.
  - Background site tabs: 0 CPU ticks while the new-tab page was active;
    returning to the new tab resumed the animation.
  - Restored 5-tab launch measured 3.5 s after launch: ~712–716 MB RSS, 2
    WebKitWebProcesses (chrome + the active tab), about 20 % of one core over
    the following 4 s while the active tab finished loading.
  - Method: RSS from `/proc/<pid>/status` (VmRSS) summed over the bowser
    process and its direct children; CPU from utime+stime deltas over 5–6 s.
  - **Phase 2 database (release build, 50,000 history rows and 2,000
    bookmarks, database 12.75 MiB; 150 runs each after seeding took 215 ms;
    medians with p95 in parentheses):**
    - history page list, `search_history("")` limit 500: **624 µs** (758 µs);
      `"rust"` limit 500: 1,499 µs (1,729 µs).
    - omnibox history lookup limit 8: `"rust"` **73 µs** (82 µs); `"rust
      ownership"` (two terms) 107 µs; a rare matching word `"cobalt"` 104 µs;
      `"article 4999"` 72 µs; **`"zzzqqq"` (no match) 22.7 ms** (p95 26.2 ms,
      max 38.4 ms) — the full-table scan worst case, as expected for a
      leading-`%` `LIKE`.
    - bookmark lookup limit 6 over 2,000 rows: 0.67–0.97 ms for matching and
      non-matching queries alike (small table); listing all 2,000 bookmarks:
      4.2 ms (6.5 ms).
    - `list_downloads(500)` on an empty table: 35 µs; recording one history
      visit (one `synchronous = FULL` transaction): **123 µs** (p95 149 µs,
      max 154 µs); `prune_history` over 50,000 rows with nothing to delete:
      53 µs; exporting 2,000 bookmarks to Netscape HTML (329 KB): 5.9 ms.
  - **Phase 2 application (release build, fresh vs. profile seeded with
    50,000 history rows):**
    - Window mapped after process start (3 runs): fresh profile **116 / 152 /
      124 ms**, seeded profile **123 / 158 / 123 ms** — the store adds no
      measurable start-up cost at this size.
    - `Ctrl+H` from a new tab until the history page pixels changed (300-row
      render, seeded profile): **395 / 399 / 349 ms** including the polling
      granularity (each poll is an ≈70 ms `xwd` capture + diff).
    - RSS after browsing the seeded history page: main process 185 MB plus
      children 383 MB (≈568 MB total: one chrome web process and two network
      processes; the page's 300 rows add little over a fresh profile).
    - Screenshots of the seeded run are kept outside the repository
      (`history_50k.png`, `omni_50k.png`).
  - **Phase 3 artwork CPU (release build, 4-core VM, nested Xephyr
    1280×1024, defaults 12 fps / density 1.0 / ten-glyph ramp / accent; fresh
    profile per mode, window mapped, 3 s settle, then utime+stime of the
    bowser process plus every descendant over 10 s of wall time, converted
    to % of one core):**

    | Mode | % of one core |
    | --- | --- |
    | artwork disabled (`enabled = false`) | 3.1 % |
    | `static` | 3.1 % |
    | `rain` | 29.3 % |
    | `horizon` | 29.7 % |
    | `aurora` | 32.1 % |
    | `plasma` | 33.1 % |
    | `tunnel` | 33.9 % |
    | `life` | 34.3 % |
    | `fractal` | 34.9 % |
    | `matrix` | 37.2 % |
    | `moire` | 43.1 % |
    | `horizon`, same profile re-sampled later | 38.0 % |
    | `horizon` on a loaded site tab | 10.0–10.2 % (artwork off, same page: 9.4 %) |

    Of the total, the chrome `WebKitWebProcess` accounts for 26–39 points
    (painting the canvas) and the main process for 2–4 points over its
    baseline. The VM was busy during the run (load average ≈2.9 on 4 cores
    including the desktop session, Xephyr and the editor), which is why the
    same `horizon` sample varied between 29.7 % and 38.0 %; treat single
    figures as ±25 %. On a loaded site tab the chrome web process was idle
    (0.1–0.5 %): the artwork added nothing measurable over the page's own web
    process. The Phase 2 renderer was measured at ≈14.7 % for `horizon`
    against a 0.99 % baseline on a quieter VM, so the absolute numbers are
    not comparable across days (today's artwork-off baseline alone is 3.1 %);
    freezing the animation (`speed = 0.0`, `enabled = false` or `static`)
    removes the cost.
  - **Phase 3.1 artwork CPU (release build, same 4-core VM, nested Xephyr
    1400×1000 with the window at 1280×820, defaults 12 fps / density 1.0 /
    ten-glyph ramp / accent / intensity 1.0; fresh profile per row, 5 s
    settle, then utime+stime of the bowser process plus every descendant
    over 10 s of wall time):**

    | Mode | % of one core | load average during the sample |
    | --- | --- | --- |
    | `static` | 2.58 % | 3.7–4.1 |
    | artwork disabled (`enabled = false`) | 2.86 % | 3.5–3.6 |
    | `wireframe` | 22.78 % | 5.1 |
    | `fractal` | 28.75 % | 5.1–5.5 |
    | `ocean` | 31.06 % | 4.8–4.9 |
    | `city` | 31.15 % | 5.1–5.2 |
    | `aquarium` | 31.42 % | 5.2–5.3 |
    | `matrix` | 31.54 % | 5.1–5.2 |
    | `plasma` | 32.37 % | 4.2–4.3 |
    | `horizon` | 33.06 % | 3.8–4.1 |
    | `terrain` | 35.34 % | 5.4–5.5 |
    | `torus` | 39.82 % | 3.8–3.9 |
    | `moire` | 41.43 % | 4.1–4.7 |

    Eleven of the 25 animated modes were sampled: 22.8–41.4 % of one core,
    median 31.5 %, against 2.6–2.9 % with artwork off or `static`. The
    Phase 3 renderer measured 29.3–43.1 % (median 34 %) over nine animated
    modes on a quieter VM; five modes appear in both samples (`horizon`
    29.7 → 33.1 %, `plasma` 33.1 → 32.4 %, `moire` 43.1 → 41.4 %, `fractal`
    34.9 → 28.8 %, `matrix` 37.2 → 31.5 %). The rebuild did not materially
    lower CPU use (two of the five shared modes went up, three went down):
    on this software-rendered display the cost is drawing the canvas every
    frame, as the Phase 3 per-process breakdown showed. The VM was busy
    (load average 3.5–5.5 on 4 cores, including the desktop session), so
    treat single figures as ±25 %. Not re-measured in this pass: artwork on
    a loaded site tab or a minimized window, and the effect of `intensity`,
    `density` or `fps` on CPU beyond what those settings change in the
    renderer.
  - **Phase 3 store search with Unicode folding (release build, 50,000
    history rows and 2,000 bookmarks in a fresh database, 150 runs each,
    median with p95 in parentheses):**
    - history page list `""` limit 500: 721 µs (1.4 ms); ``rust` limit 8:
      98 µs (195 µs); `rust ownership` limit 8: 149 µs; `rust` limit
      500: 2.2 ms (3.7 ms).
    - **no match** `zzzqqq` limit 8: **42.4 ms** (49.4 ms); a non-ASCII no
      match `ПРИВЕТ`: 44.0 ms; a two-term query with no matching row
      (`cobalt pigments` in this data set): 46.5 ms; `article 49999` (whose
      match sits near the oldest row): 58.2 ms. All of these scan and fold
      the whole table. The comparable Phase 2 worst case was 22.7 ms; the
      extra time is `bowser_fold` lowercasing every title and URL in Rust
      for every row.
    - bookmarks limit 6 over 2,000 rows: `rust` 1.76 ms, no match
      `zzzqqq` 1.74 ms, `ref` 2.23 ms; all bookmarks 4.4 ms;
      `list_downloads(500)` on an empty table 36 µs; `record_visit`
      (one `synchronous = FULL` commit) 117 µs (p95 163 µs);
      `export_bookmarks` 6.8 ms (311 KB).
    - The generated rows and their order differ from the Phase 2 data set
      (`rust` limit 8 finds its matches in the newest rows here), so only
      the full-scan figures are a like-for-like comparison.
- **Not verified here:** GitHub Actions on a hosted runner (including the
  `e2e` job); native Wayland and compositor-side move/resize/maximize paths;
  HiDPI scaling as a full layout check (only the canvas backing store is
  DPR-aware by inspection); multi-monitor placement; audio/video playback and
  codecs; native printing; screen-reader accessibility; a live
  reduced-motion toggle (the frozen state was verified through `mode =
  "static"` and `speed = 0.0`); long-running memory soak beyond the
  measurements above; a WebKitNetworkProcess crash; filesystems where `flock`
  is unavailable or not honoured; sites needing Chromium APIs, DRM or
  pop-up opener handles. From Phase 2: a real disk-full error during a
  download (truncated transfers, missing files and unwritable destinations
  were tested); the GTK save dialog's overwrite-confirmation path; whether a
  desktop actually opens a completed file or reveals it in a file manager
  after `[open]`/`[folder]`; pause/resume (unsupported by WebKitGTK
  2.54.5); the `[keybindings]` file edited by hand concurrently with a
  running settings page; concurrent writes from more than two instances
  under heavy load. For Phase 3 specifically:
  - any real transmission of consent data — there is no endpoint and none is
    claimed; what was verified is that nothing is sent and the UI answers
    "transmission unavailable";
  - the outbound log's completeness: only Bowser-initiated top-level
    navigations, submitted searches and diagnostic attempts are visible to
    Bowser; page subresources and WebKitGTK's internal network activity were
    never observable here and are documented as outside the log;
  - content-blocking effectiveness against real third-party hosts: the
    bundled hostnames cannot match the `127.0.0.1` fixtures, so the checks
    prove compilation, rule counts, per-view application, exceptions and
    honest status text, not that a specific real tracker was blocked; no
    blocked-request counter exists to cross-check;
  - GPC/DNT as HTTP headers (WebKitGTK has no API, so only the JavaScript
    signals were verified in page script); referrer-policy and
    DNS-over-HTTPS controls (no WebKitGTK API, therefore not offered);
    hyperlink auditing (the WebKitGTK setting is deprecated and does nothing;
    only the launch warning was observed); WebRTC/DNS-prefetch toggles were
    exercised through the settings API, not by measuring real WebRTC traffic;
    HTTPS-first was not exercised against a host that breaks on TLS;
  - clear-on-exit through `SIGTERM` or a crash (only the normal close path —
    window button, window-manager close and palette close — was verified);
    a `SIGTERM` exit also does not remove the instance row (the next launch
    sweeps it);
  - clipboard permission handling: WebKitGTK exposes no permission request,
    so none could be verified or offered;
  - a private window's memory being swapped or dumped (the guarantee claimed
    is only that Bowser keeps no history, session, cookie or permission data
    for it, and that its processes exit with the window);
  - the Unicode fold outside the unit-test scripts (Latin sharp S,
    Cyrillic, Turkish dotted/dottedless I, Greek) — no live e2e check types
    non-ASCII text into the omnibox; and the full-scan cost at much larger
    histories than 50,000 rows. For Phase 3.1 specifically:
  - the embedded-frame permission rule was exercised with a same-origin
    iframe fixture only (the probe counts any child frame or frame-like
    element, but cross-origin and dynamically inserted frames were not
    separately driven), and its consequence — a page that embeds frames
    cannot obtain these permissions — is intended behaviour, not a bug to
    fix;
  - cross-instance permission revocation was driven by deleting and
    inserting the database row from outside the browser (the same SQL path
    another instance's revoke uses), not by clicking revoke in the second
    window;
  - the artwork CPU figures cover 11 of the 25 animated modes, and colour
    contrast and real HiDPI rendering of the artwork were not measured;
  - the private permission export's interactive check used the debug binary
    for the first pass and the rebuilt debug binary after the label fix,
    with the release binary's backend guarded by its unit test;
  - the GitHub Actions workflow was not run.
  See [docs/ARCHITECTURE.md](ARCHITECTURE.md) for the design record and
  implementation notes.

## Verification record — Phase 5 (0.1.0-alpha.1)

Date: 2026-12-25. Tree: the working tree after Phase 5 (security hardening,
privacy defaults, tracking-protection review, artwork optimisation, memory
benchmark, packaging and alpha preparation). It is still not a Git
repository. This section describes the current build; the sections above
remain the record of their phases and are not rewritten.

**Final release binary.** `target/release/bowser`, version
`0.1.0-alpha.1`, 4,995,816 bytes, sha256
`2b2597d236b9fbfeebe93ad9175b3e4e126a9804dc6ed6d556cae4cf89101eec`. No
file under `src/`, `tests/` or `packaging/` changed after that build. After
packaging, only `tools/memory_bench.py` and documents were edited, so the
`source_tree_sha256` in `dist/build-metadata.txt` (`cf002992…`) is the tree
as packaged, not the final documentation state. The binary itself is
unaffected by those edits.

### Checks on the final tree

Run again on 2026-12-25 before this record was written
(`/tmp/opencode/final_rust_checks.log`, scratch):

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | exit 0, no warnings |
| `cargo test --locked` | **189 passed**, 0 failed, 0 ignored (Phase 4: 183) |
| `cargo build --locked` and `cargo build --locked --release` | both OK; release binary is the file above |
| `node --check src/ui/assets/app.js` | OK |
| `bash -n` on `run.sh`, `tests/e2e/run.sh`, `tests/compat/smoke.sh`, `tools/build-package.sh` | OK |
| `python3 -m py_compile` on `tests/e2e/server.py`, `tools/memory_bench.py`, `packaging/make_icons.py` | OK |
| `desktop-file-validate packaging/bowser.desktop` | OK |
| `tools/build-package.sh`, `sha256sum -c dist/SHA256SUMS` | packages built; see "Packaging" below |
| Dependency advisories | `cargo-audit` and `cargo-deny` are not installed in this VM; RustSec was checked by hand against the unchanged lockfile ([DEPENDENCIES.md](DEPENDENCIES.md) §7) |
| Secret pattern scan | 65 text files, 2 hits, both synthetic unit-test fixtures ([REPOSITORY.md](REPOSITORY.md)) |
| Relative links in `README.md` and `docs/*.md` | 0 broken |
| Hosted CI (`.github/workflows/ci.yml`) | **not run** — no repository was created or authorised |

### End-to-end suite

`tests/e2e/run.sh` on the final release binary, local fixtures only, nested
Xephyr `:98`: **393 passed, 0 failed** (`passed: 393  failed: 0`,
`E2E-EXIT=0`; log finished 18:54:07; scratch copy
`/tmp/opencode/e2e_p5_final.log`). Earlier Phase 5 e2e runs were on
pre-final builds and are not counted.

Against the Phase 4 log (362 passes), 32 checks are new and one was
replaced (362 − 1 + 32 = 393):

- **27 `p5:` permission-lifecycle checks.** The document replaces itself
  with another same-origin page while its request is in flight; an immediate
  same-origin reload with a request pending; a fresh request after that
  reload waits for its own answer instead of reusing anything stale; the
  page navigates away while its prompt is on screen; with the profile
  database exclusively locked, a request is denied even though the window
  had cached an "always allow"; after the lock is released the next request
  waits for a prompt again. After each of these the database is checked to
  hold no new permission.
- **5 new-profile defaults / presets checks**: the Privacy section starts on
  the Standard preset with the documented switches; the strict, maximum
  privacy and standard presets can be applied from the command palette; a
  preset leaves content blocking and website permissions untouched. These
  replace the former `defaults: private browsing defaults` check.
- The remaining 361 checks are unchanged and still pass.

Unit-level coverage of the same work, and what could not be exercised, are
in [SECURITY-AUDIT.md](SECURITY-AUDIT.md) §8 and "Not verified" below.

### Artwork equivalence and CPU

- 26 modes (25 animated) are unchanged; no artwork parameter, preset or
  look changed. The `balanced` performance-preset description was corrected
  in Settings and docs (it lowers the frame rate in steps; resolution and
  look stay).
- **Equivalence** (Node harness over the old and new `ART_DRAW` bodies, four
  grid sizes, seven timestamps, non-default parameters, SHA-256 of the
  framebuffer): Torus and Aurora digests identical, horizon control
  identical.
- **Node timing** (200×100 frame, median of 30 calls, renderer only): Torus
  18.821 → 15.434 ms (−18.0 %), Aurora 22.432 → 7.409 ms (−67.0 %),
  horizon control 0.942 → 0.887 ms.
- **In-app CPU A/B** (whole process tree, 12 fps, `quality` preset so the
  frame rate does not adapt, fresh profile per run, Xephyr `:97`,
  interleaved reference binaries `bowser-p5-before-art` `5917dd4d…` and
  `bowser-p5-new-art` `3a5dfb05…`, identical except the embedded `app.js`):
  - Torus, 3 pairs: 37.24 % → 28.62 % of one core (medians), paired
    differences −6.24, −8.62, −13.25 points — **−23.1 % median, clear**.
  - Horizon control, 3 pairs: flat (mean −0.50 point).
  - Aurora, 8 pairs over two trials: mean paired difference **+0.19
    point**, range −5.25 to +4.91 — **not measurable** in this VM (host
    load 3.1–3.9 from unrelated processes; WebKit's fixed page-paint cost
    dominates). No browser-level Aurora gain is claimed.
- Decision: kept both optimisations. Full tables and method are in
  [PERFORMANCE.md](PERFORMANCE.md) §8.

### Memory benchmark

Final binary, Xephyr `:97`, local non-prompting fixtures, 3 s settle,
processes selected by the profile marker in `/proc/<pid>/environ`. Stored in
`artifacts/phase5-memory.json` (corrected second run,
2026-12-25T22:08:21Z); method, per-process breakdown and scenario notes are
in [PERFORMANCE.md](PERFORMANCE.md) §8.6.

| Scenario | Procs | RSS MB | PSS MB | USS MB |
|---|---:|---:|---:|---:|
| Empty window, new-tab page | 4 | 548.7 | 292.1 | 224.3 |
| One site tab | 4 | 574.7 | 307.6 | 236.3 |
| Five site tabs | 8 | 1333.8 | 539.4 | 417.6 |
| Ten site tabs | 13 | 2276.8 | 800.1 | 647.0 |
| After tab churn (ten tabs) | 13 | 2277.9 | 801.2 | 648.1 |
| Back to empty, all site tabs closed | 4 | 575.0 | 307.4 | 235.7 |
| Soak start (five tabs + new tab) | 9 | 1531.4 | 602.0 | 474.5 |
| Soak 120 s | 9 | 1524.9 | 594.8 | 467.3 |
| Second normal instance, same profile | 14 | 2226.5 | 801.3 | 640.3 |
| After the second window is closed | 9 | 1523.8 | 593.7 | 466.2 |
| Private window next to the five-tab window | 13 | 2059.5 | 768.2 | 602.4 |
| Private window only, new-tab page | 4 | 558.1 | 301.8 | 233.9 |
| Private window only, one site tab | 5 | 752.7 | 364.0 | 265.5 |

Every scenario reported 0.0 MB swap; cleanup after each group found 0
processes. Going from five to ten site tabs adds 52.1 MB PSS per tab (a web
process each); the Bowser browser process stays at 90–97 MB PSS whatever
the tab count. The service notes carried forward: this is a two-minute
soak, fixtures are small local pages, there is no GPU process under Xephyr,
and real websites will use more.

**Harness faults found and fixed** (details in
[PERFORMANCE.md](PERFORMANCE.md) §8.7): the first full run
(`/tmp/opencode/phase5-memory-run1-flawed.json`, not used) let permission
prompt fixtures take keyboard focus, so the later scenarios silently
re-measured the same five-tab window; it also assumed `Ctrl+N` opens a
window (Bowser has no such shortcut). The corrected run uses only
non-prompting fixtures, records preconditions, starts a second `bowser`
process for the second-window scenario, and opens the private window with
`Ctrl+Shift+N`. Scenarios that were already valid in run 1 agreed with run
2 within 0.4–3 MB. Both faults were in the test harness, not in Bowser.

### Public-site compatibility

Final binary, the ten sites + unresolvable host of `tests/compat/smoke.sh`,
`WAIT=12`, one attempt, completed in about 2 min 20 s: **10 of 10 sites
rendered** (layout, text, images, styling; verified by viewing each frame)
and the invalid host showed the error state. GNU was still finishing
subresources at capture (`LOADING`, short tab title); its full title
arrived by the end of the wait. No failure and no retry. Four frames are in
`artifacts/phase5-compat-*.png`; the table is in
[COMPATIBILITY.md](COMPATIBILITY.md) §5. Not exercised on public sites:
clicks, forms, logins, uploads, downloads, consent-banner choices, video /
DRM playback, HTML5 audio, Canvas/WebGL-heavy pages, JavaScript-heavy
applications (YouTube, Reddit) and long-running SPAs.

### Packaging

- `dist/bowser_0.1.0-alpha.1_amd64.deb` — 1,828,860 bytes, sha256
  `48783856142714f9edd19f3e085c4077f048d3de7193ca6602fb333e477cc345`.
- `dist/bowser-0.1.0-alpha.1-linux-x86_64.tar.gz` — 2,233,378 bytes, sha256
  `643d54535b714c701842229ab4b1e333dca6cc20846ce37fd1b81522d854c546`.
- `dist/SHA256SUMS` verifies; `dist/build-metadata.txt` records
  `SOURCE_DATE_EPOCH 1798234899` (built 2026-12-25T21:41:39Z), the binary
  and `Cargo.lock` hashes (`faafb627…`) and the source-tree hash.
- `dpkg-deb --info` shows `Depends: libc6 (>= 2.39), libgcc-s1,
  libglib2.0-0t64 | libglib2.0-0, libgtk-3-0t64 | libgtk-3-0,
  libwebkit2gtk-4.1-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0,
  libdbus-1-3`, `Recommends: xdg-utils`, placeholder Maintainer
  `maintainer@bowser.invalid`. `dpkg-deb --contents` and `tar -tzf` list
  the expected files.
- The binary extracted from the `.deb` was started on Xephyr `:97` with a
  fresh profile: the new-tab page rendered, `config.toml` was created 0600
  with preset `standard`, `bowser.db` 0600.
- **Not done:** a real `apt install` / `dpkg -i` and removal (no root in
  this VM); launching the desktop entry from a menu; verifying on Mint,
  Ubuntu or a clean machine.

### Screenshots

Five new 1400×1000 frames taken from the final binary on Xephyr `:98` with
a throw-away profile (none touched the user's real profile), and viewed:

- `artifacts/phase5-newtab.png` — first launch, new-tab page with the
  horizon artwork, status `art horizon · 153×37 · 12 fps · balanced ·
  accent on`.
- `artifacts/phase5-settings-privacy.png` — Settings → Privacy with the
  sidebar, search box, Standard preset row and switches.
- `artifacts/phase5-settings-search.png` — search filtering by `webrtc`:
  "2 of 46 settings", Privacy section only.
- `artifacts/phase5-settings-tracking.png` — Content blocking: enabled,
  preset Standard, status "active · 100 local rules compiled", the four
  categories and their local rule counts.
- `artifacts/phase5-settings-help.png` — an expanded "what does this
  change?" explanation.

### What ran on which build

- **Final binary** (`2b2597d2…`): unit tests, the 393-check e2e suite,
  memory benchmark, public-site check, screenshots, and the extracted
  `.deb` binary run.
- **Reference artwork-only builds** (`bowser-p5-before-art`,
  `bowser-p5-new-art`): the in-app CPU A/B. The Node equivalence and timing
  harness read the old and new `app.js` directly.
- No result from an earlier Phase 5 build is presented as a final-binary
  result.

### Not verified in this phase

- Real installation and removal of the `.deb` on Linux Mint, Ubuntu or
  Debian (no root, no other machines); desktop launcher from a menu.
- Wayland, HiDPI, multi-monitor, window managers other than none-on-Xephyr,
  and non-x86_64 architectures.
- Audio/video playback, DRM, printing; Canvas/WebGL-heavy pages; YouTube
  and Reddit; public-site logins, forms, uploads, downloads, redirects and
  consent-banner choices.
- Screen readers (Orca/AT-SPI), including the settings sidebar and search;
  only code-level labels and keyboard focus styles were checked.
- A clipboard permission prompt driven through the page UI.
- Real concurrent revocation from a second window while another window has
  a prompt open (unit tests cover the cache and store paths).
- Hosted CI, `cargo-audit`/`cargo-deny`, signed packages, third-party
  security review, AppStream metainfo (waits on the licence decision).
- Hours-long memory or heap growth; memory of real websites; an in-app
  Aurora CPU saving; Torus under the adaptive `balanced` preset on the
  final binary.
- Flakiness: the only noisy measurement was the CPU A/B (host load from
  unrelated processes, addressed by interleaving and reporting paired
  differences); no e2e test failed in the final run.

## Verification record — Phase 5.1 (0.1.0-alpha.1)

Date: 2026-12-25 local time (the last package build and the end of the
soak fall on 2026-12-26 UTC). Tree: the working tree after Phase 5.1
(stabilisation, blocker fixes, final re-verification). It is still **not**
a Git repository. This section describes the final candidate; the Phase 5
record above is kept as the historical record and is not rewritten. Where
the two differ (unit and e2e counts, binary and package checksums), the
numbers below are the current ones.

### Final candidate identity

| Artifact | Size | sha256 | Notes |
| --- | ---: | --- | --- |
| `target/release/bowser` | 5,009,896 B | `b4f467db424f8a709d501eacff7170f13c1bc96cfb43df4f0c74d485898ed5de` | final candidate binary; code frozen after this build |
| `target/debug/bowser` | — | `a9adb2845f559fcd6ad6efa19eb98bf6a36826e226fc278d1ee98cb555cfb008` | debug build of the same tree |
| `dist/bowser_0.1.0~alpha.1_amd64.deb` | 1,834,840 B | `eee85abaec1d238fa1429936ad8063b32ebbe8a1bb18e5c53422e0ecf5058ea2` | Installed-Size 5084 KB; contains `/usr/bin/bowser` = `b4f467db…` |
| `dist/bowser-0.1.0-alpha.1-linux-x86_64.tar.gz` | 2,239,299 B | `8d71435e6fd6f706d9433cb6255916c14e578868fd7c909fc58703f08cd23915` | portable archive; links against the system WebKitGTK/GTK, not self-contained |
| `dist/SHA256SUMS`, `dist/build-metadata.txt` | 204 B / 2,188 B | — | `source_date_epoch: 1798234899`, `built_utc: 2026-12-25T21:41:39Z` |

`build-metadata.txt` also records `binary_inputs_sha256` (`e6c1e8a5…`,
source inputs that produced the executable) and `package_inputs_sha256`
(`59446a84…`, the additional packaging inputs). The final packages were
built after the last edit to `tools/build-package.sh`; later edits were
documentation that is not an input of the package (`CHANGELOG.md`,
`docs/PRIVACY-POLICY.md` and `docs/MANUAL.md`, which are inputs, were not
touched after the build).

Every result below was produced on this binary or these packages unless a
row says otherwise. Logs, scripts and screenshots quoted under
`/tmp/opencode/` are scratch and not part of the repository.

### Checks on the final tree

| # | Check | Result | Status |
|---|---|---|---|
| 1 | `cargo fmt --all -- --check` | exit 0 | **PASS** |
| 2 | `cargo clippy --locked --all-targets --all-features -- -D warnings` | exit 0, no warnings | **PASS** |
| 3 | `cargo test --locked` | **194 passed**, 0 failed, 0 ignored (Phase 5: 189; the additional unit tests cover preset reconciliation, the removed engine switches and exit coordination; version ordering is covered by the script self-test) | **PASS** |
| 4 | `cargo build --locked` and `cargo build --release --locked` | both succeed; release binary `b4f467db…` | **PASS** |
| 5 | `node --check src/ui/assets/app.js` | exit 0 | **PASS** |
| 6 | `sh -n run.sh`; `bash -n` on `tests/e2e/run.sh`, `tests/compat/smoke.sh`, `tools/build-package.sh`, `tools/debian-version.sh` | exit 0 | **PASS** |
| 7 | `bash tools/debian-version.sh --self-test` | all cases pass | **PASS** |
| 8 | `python3 -m py_compile` on `tests/e2e/server.py`, `tools/memory_bench.py`, `tools/stability_bench.py`, `packaging/make_icons.py` | exit 0 | **PASS** |
| 9 | `desktop-file-validate packaging/bowser.desktop` (and the installed entry inside the final `.deb` and both root filesystems) | exit 0 | **PASS** |
| 10 | `bash tests/e2e/run.sh` against `target/release/bowser`, local fixtures only | **435 passed, 0 failed** (Phase 5: 393); log `/tmp/opencode/e2e_p51_final.log` (scratch) | **PASS** |
| 11 | `bash -n`/YAML parse of `.github/workflows/ci.yml` | valid YAML; jobs `check`, `e2e`, `package`, `audit`; top-level `permissions: contents: read` added | **Review only — never run on hosted runners** |

The 42 additional e2e checks over Phase 5 cover the Phase 5.1 changes:
named presets reverting to `custom`, blocking-preset flag reconciliation,
partial and invalid preset configuration, no rewrite of the config file on
load, the removed engine no-op switches, clear-on-exit across independent
instances on one profile (including the pending marker and the
mixed-configuration case), and the re-run permission lifecycle.

### Confirmed blockers and their resolution

| Blocker | Resolution in the final tree | Evidence on the final candidate | Status |
|---|---|---|---|
| **2.1 Debian version ordering** — `0.1.0-alpha.1` sorts *before* `0.1.0~alpha.1` in dpkg and `0.1.0-alpha.1` is not older than `0.1.0`, so an upgrade to the final `0.1.0` or to any `~` prerelease would not happen | Single source of truth in `Cargo.toml` (`0.1.0-alpha.1`); `tools/debian-version.sh` converts `-` prereleases to `~` and is invoked by `tools/build-package.sh`; unit tests and the script self-test pin the ordering | `.deb` control version is `0.1.0~alpha.1`; chain below verified with `dpkg --compare-versions`; mint upgrade to a test `0.1.0~alpha.2` installed and replaced the files | **PASS** |
| **2.2 Hyperlink auditing / DNS prefetch honesty** — the privacy switches said the features were off although WebKitGTK 2.54.5 deprecated both settings into no-ops; a real `POST /ping?tag=audit` was observed with the setting false | The two switches were removed from UI and settings. Old `privacy.hyperlink_auditing` / `privacy.dns_prefetch` keys are ignored with a warning and dropped on the next save. Settings shows a read-only "engine limits" note: link auditing and DNS prefetching cannot be switched off. No ping-blocking script hack was added | Wireshark-free local fixture observation of the `POST /ping` request with the old switch false (Phase 5.1 investigation); config/e2e tests for warning and removal; docs updated ([PRIVACY.md](PRIVACY.md) §9, [PRIVACY-POLICY.md](PRIVACY-POLICY.md)) | **PASS** (disclosure fixed; engine limit remains, Low residual) |
| **2.3 Preset inconsistency** — applying a preset and loading a saved preset used different rules; a config that matched a named preset could show contradictory flags | One `PrivacyPresetValues` table used by both `apply_preset` and load reconciliation; contradicting value → `custom` with a warning and the stored values left untouched; the file is never rewritten on load; explicit `custom` stays; any individual field patch → `custom`; a partial named preset is filled with defaults then reconciled; `matching_named_preset()`; blocking presets remain authoritative and disagreeing explicit category flags are ignored and normalised in memory | New unit tests plus e2e preset scenarios; 194 unit / 435 e2e | **PASS** |
| **2.4 Clear-on-exit with several instances** — the first window to close cleared data while another window on the same profile was still open | `storage::ExitCoordinator`: shared `flock` on `exit-lock`, exclusive `exit-close.gate`; a closer drops the shared lock then `try_lock`s the gate; success means it was the last normal window, which clears when its own `clear_on_exit` is set or a pending marker exists; a non-last window with `clear_on_exit` writes a pending marker; coordination, marker or clear failure keeps the window open when clearing is needed; private windows never coordinate; files 0600 | New unit tests and e2e clear-on-exit scenarios across independent instances (pending marker, mixed configuration) | **PASS** |

### Debian version-ordering tests

```text
$ bash tools/debian-version.sh --self-test
(all cases pass)

$ dpkg --compare-versions A lt B
0.1.0~alpha.1 < 0.1.0~alpha.2   OK
0.1.0~alpha.2 < 0.1.0~beta.1    OK
0.1.0~beta.1  < 0.1.0~rc.1      OK
0.1.0~rc.1    < 0.1.0           OK
0.1.0-alpha.1 < 0.1.0           NOT true  (the original defect, shown by the same command)
```

The packaged control file reports `Version: 0.1.0~alpha.1`. The built
package was installed over the candidate package and over a test
`0.1.0~alpha.2` in the Mint root filesystem; a plain `apt-get install -y`
of the older version was refused as a downgrade (exit 100) unless
`--allow-downgrades` was passed, which is the expected apt behaviour.

### Configuration migration

- Planned migration of old config files is covered by unit tests and the
  preset/warning e2e scenarios; old `privacy.hyperlink_auditing` and
  `privacy.dns_prefetch` keys only warn and are removed on the next save,
  and loading never rewrites `config.toml`.
- **NOT TESTED:** migration of a real Phase 5 user profile. No existing
  user profile or `uploads/` content was touched; all runs used fresh
  profiles.

### Installation, removal and launch

| Distribution | Steps exercised with the final packages | Result | Status |
|---|---|---|---|
| Linux Mint 22.3 (WebKitGTK 2.50.3, GTK 3.24.41) | candidate: `apt-get install` from local `.deb`; remove keeping profile; reinstall; upgrade to test `0.1.0~alpha.2`; refusal of a plain downgrade. Final package: `apt-get install --allow-downgrades --reinstall`, `dpkg-query`, `ldd`, desktop entry validation, installed-binary launch with a local HTTP fixture | exit 0; `install ok installed \\| 0.1.0~alpha.1 \\| 5084`; installed binary sha256 `b4f467db…`; `desktop-file-validate` OK; 256×256 icon present; no missing libraries; window opened and rendered `http://127.0.0.1:8097/` (title `Final package fixture — bowser`, page script ran); all processes exited on close | **PASS** (final reinstall and launch); full lifecycle **PASS** on the candidate package in the same rootfs |
| Debian 13 (WebKitGTK 2.54.5, GTK 3.24.49) | final package: `apt-get install --reinstall`, `dpkg-query`, `ldd`, desktop entry validation, installed-binary launch with the same local fixture | exit 0; `install ok installed \\| 0.1.0~alpha.1 \\| 5084`; installed binary `b4f467db…`; `ldd` no missing libraries; window opened and rendered the fixture with its script output; all processes exited on close | **PASS** for install/reinstall/launch; remove, upgrade and downgrade-refusal were **NOT TESTED** on Debian 13 |
| Ubuntu 24.04 | unprivileged `bubblewrap` root filesystem, `apt-get install` of the package | base packages fail to configure in the test container (`chown`/`dpkg-statoverride`: `Invalid argument`); Bowser was never reached | **BLOCKED** (environment, not a Bowser failure) |

All installation work happened in isolated root filesystems under
`~/.cache/p51-rootfs/` and never touched a real profile, the host's
installed system or `uploads/`. Launching the browser from a desktop menu
and installing on real hardware or a full VM were **NOT TESTED**.
Screenshots of the installed final package in both root filesystems are
in `artifacts/phase5.1-mint-installed.png`; the Debian one is in scratch
(`/tmp/opencode/ui51-shots/final-debian-installed.png`).

### Website compatibility (final candidate)

Static smoke check (`tests/compat/smoke.sh`, fresh profile, 1400×1000):
ten of ten sites left the new-tab page and the unresolvable host showed
the error page. All ten are classified **rendered**; the invalid host is
**error state as expected**. Enter → first title change: example 280 ms,
wikipedia 287, mdn 288, github 286, hackernews 287, debian 295, gnu 301,
duckduckgo 336, w3c 293, lwn 301 (not page-load times).

Interactive session on a second fresh profile:

| Target | What was exercised | Observed | Classification |
|---|---|---|---|
| en.wikipedia.org/wiki/WebKit | load; search field; type query; Enter; select all + copy; back/forward | Article with images, infobox, sidebars rendered; search results page; copied 41,863 bytes; history navigation worked | **Fully exercised and working** |
| html.duckduckgo.com/html/ | load; type query in the field; Enter | Server-rendered results list with titles, URLs, snippets | **Fully exercised and working** |
| developer.mozilla.org/en-US/ | load; mouse-wheel scroll | Dark front page, navigation, cards, sticky header; scrolled to news and contributions | **Fully exercised and working** (rendering and scrolling only) |
| 127.0.0.1:8098 local paste fixture | new tab; click an input; Ctrl+V of known clipboard text; close tab | Input received the clipboard text and the page mirrored it in its title | **Fully exercised and working** |
| github.com | load; Reject in cookie banner; mouse-wheel scroll | Header, navigation, sign-up controls, cookie banner; Reject dismissed the banner; scrolling worked; the hero headline was not seen | **Partially working** |
| www.youtube.com | load; wait 10 s | Signed-out shell: header, search field, sidebar, "Try searching to get started" panel; no video playback | **Partially working** (shell only; playback/audio not tested) |
| www.reddit.com | load; wait 10 s | Feed, subreddit sidebar, post text, voting controls and a sign-in modal rendered; an inline promoted video showed `This video cannot be played.` | **Partially working** (feed renders; embedded ad video did not play) |
| nonexistent.invalid | load | WebKit error page with Bowser's status-bar notice | **Error state as expected** |

**NOT TESTED on public sites:** signing in, posting, uploading, payments,
downloads from public sites, audio, fullscreen/DRM video, screen sharing,
WebGL-heavy games, long-lived single-page apps, and any site from inside
the Mint/Debian root filesystems (only the local fixture was loaded
there). A public-site test of the package-installed binary was not done.

### Performance and stability

- **Artwork CPU matrix:** all 18 cells completed on the final binary (no
  early exit, 4 processes alive after each cell). Single round per cell,
  10 s sample after 5 s settle, percent of one core: Disabled 2.6;
  Static 2.9; Balanced Torus 29.2 / Aurora 34.0 / Horizon 25.4 / Matrix
  22.7; Quality 30.1 / 34.7 / 27.4 / 22.9; Low-power 17.0 / 19.3 / 14.2 /
  12.9; Custom (render_scale 0.75) 29.2 / 33.7 / 26.2 / 21.7. Host load
  during the cells 0.35–1.01. Data: `artifacts/phase5.1-cpu.json`;
  discussion and limits in [PERFORMANCE.md](PERFORMANCE.md) §9.1.
  **PASS** (measurement completed; single-round noise applies).
- **30-minute stability soak** (`tools/stability_bench.py --seconds 1800
  --sample-seconds 30`, final binary, default config, fresh profile,
  display `:98`): 246 scripted actions, **245 succeeded**; one `navigate`
  at t ≈ 416 s did not see the expected window title within the 12 s
  wait (13,024 ms) and the bench continued — the next and all later
  actions succeeded, no process died and the window remained usable. The
  cause of that single timeout was not captured and the run was not
  repeated. Responsive actions: 243 timed, median 1,101 ms, max
  2,031 ms. Active phase (10 min): PSS 358–457 MB, 5–6 processes,
  189–237 file descriptors, CPU median 26.1 % of one core. Idle phase
  (20 min): PSS 396.0–441.3 MB, first-half median 438.7 MB vs second-half
  438.6 MB (flat), 236–237 file descriptors, 6 processes throughout, CPU
  median 0.1 % (probe samples 1.6–2.1 % after the phase boundary).
  At the end: `bowser` 94.8 MB PSS, network 58.1 MB, web 285.4 MB;
  history 239 rows. Closing the normal window ended every process in
  1.3 s, `leftover_pids` empty, `session.json` 348 bytes written. Data:
  `artifacts/phase5.1-stability.json`; figures and limits in
  [PERFORMANCE.md](PERFORMANCE.md) §9.2. **PASS**, with one recorded
  action failure and no full re-run.
- **Screenshots:** new-tab page at 1366×768
  (`artifacts/phase5.1-newtab-1366.png`), privacy settings at 1024×768
  (`artifacts/phase5.1-settings-privacy-1024.png`), tracking settings
  at 1024×768 and 1280×820, installed final package at 1280×820, and
  public-site frames at 1400×1000 (Wikipedia, GitHub, DuckDuckGo) were
  inspected visually. **HiDPI / fractional scaling, Wayland and
  multi-monitor are NOT TESTED.**

### Build and packaging reproducibility

- **Packaging:** two consecutive runs of `tools/build-package.sh` on the
  unchanged inputs produced byte-identical `.deb`, tarball, `SHA256SUMS`
  and `build-metadata.txt` (`SOURCE_DATE_EPOCH` fixed to 1798234899;
  `dpkg-deb -I/-c`, `tar -tzvf` and `desktop-file-validate` on the
  extracted entry all succeed). **PASS** (same host and toolchain).
- **Compilation:** a clean release build into an empty target directory
  (`CARGO_TARGET_DIR=/tmp/opencode/repro-target cargo build --release
  --locked`, 154 crates compiled in 2 m 40 s) produced a binary
  byte-identical to `target/release/bowser` (5,009,896 bytes, sha256
  `b4f467db…`). Log: `/tmp/opencode/repro_build.log` (scratch). **PASS**
  on this host and toolchain (rustc/cargo 1.100.1); a rebuild on another
  machine, in a different path or with a different toolchain was **NOT
  TESTED**, and no independent reproducible-build verification was done.
- **Signing:** the process for signing release artifacts and publishing
  the public key is documented in [REPOSITORY.md](REPOSITORY.md); no key
  was generated and no artifact is signed. **Prepared — NOT EXECUTED**
  (owner decision R5).

### Repository hygiene

- Secret scan (patterns for private keys, cloud/API tokens, JWTs,
  credential-bearing URLs; prints file names and pattern names only):
  **69 files scanned, 2 hits**, both synthetic strings in Rust unit tests
  (`src/privacy/mod.rs:201` and `src/store/mod.rs:1837`, asserting that
  credentials in internal URLs and bookmark URLs are stripped/rejected).
  Excludes `artifacts/`, `dist/`, `target/`, `uploads/` and caches.
  **PASS** with that caveat; it is a pattern scan, not a guarantee.
- No `git init`, no commit, no remote, no push, no `.git` directory; no
  `LICENSE` file was created. **Hygiene state: PASS; publication steps:
  BLOCKED on owner decisions.**
- Link check over the Markdown files: all relative links and anchors
  resolve; the final run after the last documentation edit is recorded in
  the closing note of this section.
- Repository file counts for the first commit were refreshed in
  [REPOSITORY.md](REPOSITORY.md).

### Licensing

No licence has been chosen. `Cargo.toml` still carries
`license = "MIT"` as an intention, `packaging/copyright` says
`License: UNRESOLVED`, there is no `LICENSE` file, and the maintainer
string is the placeholder `Bowser project (no published maintainer
address yet) <maintainer@bowser.invalid>`. [LICENSING.md](LICENSING.md)
compares MIT, Apache-2.0, MPL-2.0 and GPL-3.0 for this project, evaluates
MPL-2.0 (weak per-file copyleft, patent grant, compatible with the
current dependency set, but adds notice obligations), lists the
consistency points L1–L11 and the identity/contact items a licence text
needs. **BLOCKED on the owner (R1); no licence text was written.**

### CI and dependency audit

- `.github/workflows/ci.yml`: jobs `check` (fmt, locked clippy, unit
  tests, debug and release builds, JS/shell/Python/desktop syntax,
  version self-test), `e2e` (starts Xvfb, runs the e2e suite),
  `package` (builds and checks the package) and `audit` (RustSec
  advisory check); top-level `permissions: contents: read` added in
  Phase 5.1; action versions are pinned to major tags, not to commit
  SHAs. **NOT TESTED — the workflow has never run on hosted runners** and
  cannot until the owner authorises a repository and push.
- Dependency advisories were checked manually against RustSec during
  Phase 5 and `Cargo.lock` is unchanged since; no `cargo-audit` or
  `cargo-deny` binary exists in this environment, so the automated audit
  job and any newer advisories are **NOT TESTED** here
  ([DEPENDENCIES.md](DEPENDENCIES.md) §8).
- No third-party security review, no AppStream metainfo (waits on the
  licence), no signed packages, no hosted release.

### Not verified in Phase 5.1

- Installation on Ubuntu 24.04 (blocked as above); Debian 13 remove,
  upgrade and downgrade; real hardware or full VMs; desktop-menu launch.
- Migration of a real Phase 5 profile; any test that touches a real user
  profile or `uploads/` (by design none was run).
- Wayland, HiDPI/fractional scaling, multi-monitor, audio/video playback
  with sound, DRM, printing, screen readers (Orca/AT-SPI), GPU
  acceleration and non-x86_64 architectures.
- Hosted CI, `cargo-audit`/`cargo-deny`, third-party security review,
  signing keys, hosted release.
- A second 30-minute soak; hours-long memory growth; memory of real
  websites; the adaptive lowering of the `balanced` preset; CPU-matrix
  repeat rounds and confidence intervals.
- Public-site browsing with the package-installed binary; logins,
  uploads, payments or downloads on public sites.

### Summary of statuses

| Result | Items |
|---|---|
| **PASS** | fmt, locked clippy, 194 unit tests, debug/release builds, syntax checks, desktop entry, version-ordering self-test and chain, 435 e2e checks, blockers 2.1–2.4, Mint 22.3 full lifecycle + final reinstall/launch, Debian 13 final install/reinstall/launch, smoke compatibility (10 sites + error page), interactive compatibility rows marked working or partially working, 18-cell CPU matrix, 30-minute soak (with one failed action recorded), packaging reproducibility, clean release rebuild byte-identical, desktop-file validation on installed entries |
| **FAIL** | none at suite level; one scripted soak action (a navigation) failed and is recorded, not hidden |
| **BLOCKED** | Ubuntu 24.04 installation (test container); licensing (owner R1); Git/hosted CI/publication (owner R2–R4); signing (owner R5, prepared only) |
| **NOT TESTED** | everything in "Not verified in Phase 5.1" above |

### Closing checks after the last documentation edit

- Link check over all Markdown files in the tree: **244 links checked,
  0 problems**.
- Secret pattern scan: **69 files, 2 hits** (the two synthetic unit-test
  strings listed under "Repository hygiene"), unchanged.
- All build and package input files for the final binary and packages
  (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `src/`,
  `packaging/`, `tools/build-package.sh`, `tools/debian-version.sh`,
  `CHANGELOG.md`, `docs/PRIVACY-POLICY.md`, `docs/MANUAL.md`) were
  re-hashed after the documentation edits and still match
  `binary_inputs_sha256` (`e6c1e8a5…`) and `package_inputs_sha256`
  (`59446a84…`) in `dist/build-metadata.txt`, so the packages in
  `dist/` still correspond to the tree.
- No `.git` directory and no `LICENSE` file exist in the workspace.