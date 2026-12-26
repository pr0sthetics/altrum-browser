# Altrum Browser

> **This file is the full reference manual.** It was the README through
> Phase 4 and is kept as the detailed guide to every feature, setting and
> internal page. For the short overview see [../README.md](../README.md).
> Relative links to other documents were adjusted when the file moved
> into docs/; anchors are unchanged.

A terminal-inspired desktop web browser for Linux. Altrum pairs a real web
engine (WebKitGTK 4.1, embedded through Wry/Tao) with an original, keyboard-first
character-cell chrome: monospace everywhere, thin borders, a nearly black
palette and an amber accent.

This is **Phase 4** — "Security, Privacy Hardening, Performance and Everyday
Reliability" — the preparation pass for a first public alpha, on top of
Phase 3.1 ("ASCII Artwork Overhaul, Privacy Refinement and Repository
Preparation"), Phase 3 ("Privacy, User Autonomy, Personalization and
Reliability"), Phase 2 ("Persistence, Internal Pages and Browser
Productivity"), Phase 1 and its hardening and stabilization passes: it is a
working browser for everyday http(s) pages, not a mock-up. Navigation, tabs,
omnibox search, find-in-page, zoom, printing, config and session restore,
persistent searchable history, bookmarks with Netscape HTML import/export, a
downloads manager, internal pages (`browser://newtab/`, `/history`, `/bookmarks`,
`/downloads`, `/settings`, `/about`), a command palette, a settings page that
validates and saves `config.toml` and configurable keybindings are joined
by a consent centre in which every optional data-sharing category is off by
default (and transmits nothing — Altrum names no collection endpoint), a
privacy dashboard, an outbound-request transparency log, private windows in a
separate ephemeral OS process, website permission prompts with per-origin
decisions, cookie policy and clear-on-exit controls, local tracker/ad content
blocking with per-site exceptions, twenty-six locally generated artwork modes
with a categorised picker, live preview and per-mode parameters,
concurrent-download ownership and exportable local diagnostics.

Phase 4 hardens that foundation and makes the artwork measurably cheaper. The
artwork renderer now paints through cached glyph tiles into a preallocated
framebuffer, offers **quality / balanced / low-power / custom** presets with a
configurable frame-rate ceiling and render scale, lowers its own frame rate
when frames run late, and stops completely when the page or window is not
visible: the default preset uses about 29–30 % less artwork CPU than the
previous renderer (median of 25 modes), low-power mode 42–69 % less — with
figures, conditions and caveats in
[docs/PERFORMANCE.md](PERFORMANCE.md). Permission requests are now capped
and time out instead of hanging, storage-access requests from pages are denied
explicitly, and the security, privacy, tracking-protection and dependency
postures are written up with their gaps named. Features that belong to later
phases are absent rather than stubbed. See [Limitations](#limitations) and
[the architecture notes](ARCHITECTURE.md).

Where the details live:

- [docs/ARCHITECTURE.md](ARCHITECTURE.md) — design record and implementation notes
- [docs/SECURITY-AUDIT.md](SECURITY-AUDIT.md) — trust model, security findings and fixes
- [docs/PRIVACY.md](PRIVACY.md) — privacy audit: local data, consent centre, outbound log
- [docs/TRACKING-PROTECTION.md](TRACKING-PROTECTION.md) — bundled lists, limits and the filter-list decision
- [docs/PERFORMANCE.md](PERFORMANCE.md) — benchmarks, artwork CPU before/after, gaps
- [docs/DEPENDENCIES.md](DEPENDENCIES.md) — dependency inventory, RustSec scan, WebKitGTK/distro updates, licensing status
- [docs/COMPATIBILITY.md](COMPATIBILITY.md) — reliability checks and public-site compatibility
- [docs/ALPHA-READINESS.md](ALPHA-READINESS.md) — what is ready for an alpha and what is not
- [docs/LIMITATIONS.md](LIMITATIONS.md) — the full limitations list
- [docs/ARTWORK-REFERENCES.md](ARTWORK-REFERENCES.md) — artwork influences and licences
- [docs/VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md) — the Phase 1–3.1 verification record

Existing Bowser profiles keep their original directories and database name.
The examples below use the new installation defaults. Open `browser://about`
to see the paths in use. Screenshots and past test results predate the rename.

## Building and running

Requirements:

- Linux with GTK 3 (3.24+) and WebKitGTK 4.1 development files, plus a C
  compiler and `pkg-config`. On Debian/Ubuntu the packages are
  `libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev
  libsoup-3.0-dev` (pkg-config names: `gtk+-3.0`, `webkit2gtk-4.1`,
  `javascriptcoregtk-4.1`, `libsoup-3.0`). Altrum is built and checked against
  WebKitGTK 2.54.5 and GTK 3.24.
- Rust 1.92 or newer (`rust-version` in `Cargo.toml`; checked with rustc
  1.92.0). `rust-toolchain.toml` pins the exact tested compiler, `1.100.1`,
  with `rustfmt` and `clippy`, so every checkout and CI run uses the same
  toolchain instead of whatever `stable` is that day. To update it: change
  `channel` in `rust-toolchain.toml` and the `dtolnay/rust-toolchain@…` tag in
  `.github/workflows/ci.yml` together, run the full check list below (including
  the JS/shell syntax checks and the e2e suite), and only lower `rust-version`
  after checking with that exact older compiler.

```sh
./run.sh              # builds target/release/altrum when needed, then runs it
# or directly:
./target/release/altrum
```

`run.sh` rebuilds with `cargo build --release --locked` when the binary is
missing, when `ALTRUM_REBUILD=1` is set, or when anything under `src/`,
`Cargo.toml`, `Cargo.lock` or `rust-toolchain.toml` is newer than the binary,
so a stale executable is never launched. `Cargo.lock` is committed and all
builds use `--locked`.

Checks are wired into `.github/workflows/ci.yml` for pushes and pull requests
as two jobs on `ubuntu-24.04`: `check` (fmt, `clippy -D warnings`, unit tests,
debug and release builds with the WebKitGTK 4.1 packages installed, and syntax
checks for the embedded JS and the shell scripts) and `e2e` (installs
`xvfb xdotool xclip openssl`, builds the release binary and runs
`tests/e2e/run.sh` with `DISPLAY` unset so the script starts its own private
Xvfb; the browser tests need no window manager). The workflow was authored
here but has **not** been executed on GitHub (no runner access from this
workspace); the same commands were run locally with the pinned toolchain:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --locked
cargo build --release --locked
node --check src/ui/assets/app.js
sh -n run.sh
bash -n tests/e2e/run.sh
python3 -m py_compile tests/e2e/server.py
bash tests/e2e/run.sh          # release binary, about 5–8 minutes
# declared MSRV, optional:
cargo +1.92 check --locked --all-targets
```

### End-to-end checks

`tests/e2e/run.sh` drives the real binary (release if built, else debug;
`ALTRUM_BIN` overrides) in throw-away XDG profiles against local fixtures
only — `tests/e2e/server.py` serves HTTP and a self-signed HTTPS endpoint on
`127.0.0.1` using only the Python standard library, so no external site is
contacted. Requirements: `python3`, `openssl`, `xdotool`, and an X11 display.
If `DISPLAY` is unset the script starts a private nested server: `Xvfb` when
installed, otherwise `Xephyr` on a host display that answers (`:0`–`:2`, or
set `E2E_HOST_DISPLAY`). It takes about 5–8 minutes depending on machine load
(about 8 minutes for the 318-check run on a busy 4-core VM) and prints one
`PASS`/`FAIL` line per check plus `passed: N  failed: M`; the exit status is non-zero
if anything failed. `KEEP=1` keeps the temporary profiles and `E2E_DEBUG=1`
prints window/pid diagnostics to stderr.

There are **318 checks**: the 59 Phase 1 checks, the 101 Phase 2 checks, the
90 Phase 3 checks and the 68 Phase 3.1 checks.

The Phase 1 checks observe only external behaviour: window title and count,
the saved session file, the number of WebKitWebProcess children of the
browser, and reports the trust-probe page sends back to the fixture server.
They cover redirect handling and the resulting session URL; the trust probe
(`ipc`, `recv`, `wry`, `webkit`, `webkit_message_handlers` undefined, `fetch`
of `browser://` and `file://` blocked, a `browser://` iframe never loading);
pop-ups (a real click running eight `window.open` calls yields exactly three
tabs and no native window, closing them releases their web processes);
self-signed TLS refused (document never commits, failed URL remembered, chrome
process alive); site web-process crash (noticed, no automatic reload for
1.5 s, title kept, `Ctrl+R` starts a new process and reloads); session file
mode/version/permissions/lock and no temporary leftovers; restore across
restart; a second instance on the same profile browsing normally while its
tab never reaches the session file, the lock holder's tab surviving its
shutdown; a newer-version session left byte-for-byte untouched with no backup
rename; and malformed sessions moved to `session.json.invalid` and
`session.json.invalid.1` without clobbering the earlier backup.

The Phase 2 checks add, in eight throw-away profiles:

- **Store:** `altrum.db` is created in the data directory, `PRAGMA
  user_version` is 1, the tables are `bookmarks`, `downloads`, `history` and
  `meta`, the file is `0600` and the data directory `0700`.
- **History:** a direct visit, a 302 redirect to the same page and a second
  page are recorded; revisiting merges into one row with `visit_count` 3 and
  keeps the page title; a page whose TLS certificate is refused is not
  recorded; no `https`, internal or empty-title rows exist; the URL with
  embedded credentials loads but `alice:secret` never appears in the
  database; "Clear all history" from the palette empties the table.
- **Internal pages:** `Ctrl+H`, `Ctrl+Shift+O`, `Ctrl+J`, `browser://settings`
  and `browser://about` switch the window title to `history`, `bookmarks`,
  `downloads`, `settings` and `about`.
- **Bookmarks:** `Ctrl+D` opens the editor; saving stores title, folder and
  tags; pressing `Ctrl+D` on a saved URL edits in place (still one row) and
  the edit updates the title; palette export writes
  `$XDG_DATA_HOME/altrum/bookmarks.html` (`0600`, Netscape bookmark format);
  palette import reads a Netscape HTML file chosen in the native dialog:
  nested folders and tags survive, the second link is added, a duplicate URL
  in the file is skipped (3 rows, one row for the target URL).
- **Palette and config:** a palette theme entry rewrites `config.toml` (`0600`)
  with the chosen theme; "Restore default settings" writes `carbon` back; a
  second theme change persists again.
- **Config file handling:** a pre-written `config.toml` with an invalid font
  size (`99`) is *not* rewritten at load; the next save from the UI stores the
  validated size `13` and keeps the valid download directory, `ask = false`
  and keybinding overrides.
- **Keybindings:** with `about = ["F2"]`, `history = ["F3"]` and
  `bookmarks = ["Ctrl+D"]` in the file, `F2` opens About, the displaced
  `Ctrl+H` no longer opens History, `F3` does, and `Ctrl+D` opens Bookmarks
  without creating or editing a bookmark (still 3 rows).
- **Downloads (`ask = false`):** an attachment completes in the configured
  directory with the suggested name and full 4096-byte body, recorded as
  `completed|report final.txt|4096|4096`; a second file with the same name is
  saved as `report final (1).txt`; the traversal name `../../escape.sh` is
  reduced to `escape.sh` inside the download directory; a truncated transfer
  is recorded as `failed` with reason `transfer interrupted: received 1200 of
  1048576 bytes` and its partial file is removed; a slow transfer is cancelled
  with the downloads page's `[cancel]` button, recorded as `cancelled` with
  `cancelled by user` and its partial file deleted; five rows remain, none
  active, and the download directory holds only the three finished files.
- **Recovery:** a corrupt database is moved to `altrum.db.invalid` with its
  exact bytes and a fresh valid database takes its place on the new-tab page,
  browsing and recording normally; a database written by a "newer Altrum"
  (schema 99) leaves the browser working without persistence and the file
  byte-for-byte untouched with no backup rename, before and after the window
  closes.
- **Retention and opt-out:** a seeded database keeps its fresh row while the
  row older than `retention_days` is removed at startup; with
  `history.enabled = false` browsing works and the new visit is not recorded.
- **Two instances:** both instances browse and record history into the same
  database, `PRAGMA integrity_check` returns `ok`, and only the session-lock
  holder writes the session file.
- **Omnibox (fresh profile, local search engine):** typed search terms use the
  configured engine and the search page is recorded in history; after a
  history visit, a bookmark and a closed tab, the suggestions are
  `[search, history]` (`ArrowDown` opens the history entry), `[search,
  bookmark]` (`ArrowDown` opens the bookmark), a typed address opens directly
  from the first suggestion, and `Escape` closes without navigating.

The Phase 3 checks add, in two more throw-away profiles (a normal profile
reused across several restarts, and profiles for the ownership/recovery and
migration checks):

- **Store v2 and migration:** a fresh `altrum.db` has `user_version` 2 with
  the `permissions` and `instances` tables and `downloads.owner`; a running
  instance registers itself, and a clean exit unregisters it. A real schema-v1
  database (history row, bookmark, finished download and one in-flight row)
  is upgraded in place to version 2 when Altrum launches: the new tables and
  `meta` record appear, history, the bookmark and the finished download (now
  with an empty owner) are preserved, the old unowned in-flight row is swept
  to `interrupted`, and `PRAGMA integrity_check` returns `ok`.
- **Consent and artwork persistence:** "Privacy: disable all optional data
  sharing" from the palette writes every category `false` in `config.toml` and
  leaves unrelated privacy settings intact; "Artwork: random mode" saves a
  different animated mode; custom speed and a mode-specific parameter survive
  the rewrite and a restart; the random mode, speed, parameter, consent and
  privacy/permission switches all reload correctly after relaunch.
- **Permissions:** a fresh notification request is denied by `Escape` (default
  deny) and stores no row; `Shift+Tab` to `[always allow on this origin]` + `Enter`
  stores `allow` for exactly `http://127.0.0.1:port|notifications`, and the next
  request is granted without a prompt; the same fixture on `localhost:port`
  is a separate origin where `Tab` + `Enter` always-denies it; the stored allow is
  untouched; a stored deny denies without a prompt. After a restart the
  stored decisions still apply, and a global "block notifications" switch
  overrides the stored allow (denied, no prompt).
- **Private windows:** `Ctrl+Shift+N` opens a second window in a separate OS
  process that is not a registered instance; a cookie set there is fresh,
  survives inside the window and is invisible to a later private window;
  private URLs never reach history or `session.json`; a private download
  completes on disk but never enters the persistent table; closing the
  private window ends its process; meanwhile the normal window keeps
  browsing, recording history and saving its own session.
- **Clear-on-exit:** with the switch on, the normal window's cookie persists
  during the session and is gone after a clean close (window closed from the
  palette) and relaunch; a cookie set after the relaunch persists normally.
- **Download ownership and recovery:** a first instance starts a long
  download; a second instance starting meanwhile does not mark that active
  download interrupted, both instances are registered, the same URL
  downloaded by both produces two rows owned by the instance that started
  each, three concurrent downloads all complete to distinct files and
  owners, and the completed rows are unchanged when the second instance
  exits cleanly. When an owner process has died, its orphaned active
  download is marked `interrupted` on the next launch, the dead instance row
  is removed and replaced by the new one, and finished rows are untouched.
- **Defaults:** every optional data-sharing category is off, clear-on-exit
  is off, no permission category is globally blocked, and content blocking
  starts on the `standard` preset.
- **Phase 5.1 additions:** two normal instances on one profile with
  clear-on-exit on: the first sets a cookie, the second sees it, closing the
  first leaves a pending marker and does **not** clear the cookie, the last
  window clears it on close and removes the marker, and a relaunch finds the
  cookie gone. A second pair checks that a pending request is honoured by a
  last window whose own clear-on-exit is off, and that a close which cannot
  write the marker stays open. Old config keys (`dns_prefetch`,
  `hyperlink_auditing`), a preset that contradicts its values, and a partial
  preset-only config are loaded without rewriting the file; the next save
  drops the old keys and writes the reconciled preset label.

The Phase 3.1 checks add:

- **Artwork controls and parameters:** a profile with custom `intensity`,
  `accent_color` (`#44DDAA` is normalised to `#44ddaa`), `reduced_motion`,
  fps, amplitude, horizon and per-mode parameters keeps every valid value
  through a settings save, while an out-of-range parameter
  (`aquarium.fish = 99`), an unknown one and a non-numeric one are dropped
  from `[artwork.params]`; loading alone never rewrites the file. A second
  profile full of out-of-range artwork values keeps them on disk until a save
  and is then repaired to the defaults (`speed = 1.0`, `intensity = 1.0`,
  empty `accent_color`, `fps = 12`, `reduced_motion = "pause"`, amplitude
  34, horizon 63, bad parameters dropped).
- **Shuffle on launch:** with `shuffle_on_launch = true` and `mode = "static"`
  saved, the window's first state triggers the random-mode command: the
  placeholder is replaced by one of the 25 animated modes, and the other
  custom artwork settings survive that save.
- **Every mode starts:** all 26 modes are launched in their own profile; the
  window must map, stay up for 2.4 s and show no panic in the log.
- **Cross-instance permission revocation:** instance A stores "always allow"
  for notifications through the prompt. Instance B starts on the same
  profile. While A keeps running, the stored row is deleted directly in the
  database (the effect another instance's revocation has): A's next request
  is not granted and raises a fresh prompt, which `Esc` denies without storing
  anything. The opposite direction is checked too: an `allow` row inserted by
  "another instance" is honoured by A without a restart or a prompt.
- **Withdrawn prompts:** with no stored decision left for the fixture origin,
  a notification request opens a prompt that by itself neither grants nor
  denies (the page's reports and the permissions table are unchanged while it
  waits). Navigating the tab to another page while that prompt is open
  abandons it — still no grant, no denial and no stored decision. Returning
  and asking again raises a fresh prompt, which `Esc` answers with a one-off
  denial.
- **Embedded frames:** a page that embeds a small same-origin iframe and asks
  for notifications is denied automatically: the fixture reports `denied`, no
  prompt is shown for a grant, and no permission row is stored.

The Phase 4 checks add:

- **Embedded frames in depth:** a cross-origin iframe nested inside a
  same-origin frame is denied without a prompt and stores nothing; a frame
  inserted right before the request triggers the same automatic denial; once
  the frame is removed, the next request waits for an ordinary prompt, which
  `Esc` answers as a one-off denial.
- **Stalled and flooding pages:** a page that asks for notifications and then
  blocks its own main thread for 3.8 s (no timer gap) gets no prompt and is
  denied at the 2 s probe deadline, stores nothing, and the window stays
  responsive. Eight concurrent notification requests from one click are
  coalesced by WebKitGTK — seven refused at once, one prompt waiting — and
  `Esc` answers the remaining one, so all eight end denied, never granted
  and nothing is stored.
- **Pending prompts at navigation and tab close:** a page that navigates
  itself away while its prompt is pending gets no grant, no stored decision
  and leaves the queue usable; closing the tab with a pending prompt returns
  to the other tab, never grants, stores nothing and the next request in the
  remaining tab prompts and answers normally.
- **Artwork performance settings:** a profile with
  `performance = "custom"` and `render_scale = 0.6` keeps both through a
  settings save and is not rewritten on load; out-of-range values
  (`performance = "turbo"`, `render_scale = 3.0`) stay on disk until the next
  save and are then repaired to `balanced` and `1.0`.

Two harness details matter on a nested server without a window manager.
The suite types through `xdotool type --clearmodifiers`: without it a single
stuck modifier on the X server makes every `type` call silently do nothing,
which showed up as dozens of unrelated typing failures in one development
run. And the `focus()` helper raises the target window before moving the
pointer into it: with no window manager every window maps at the same
position, so in the two-instance checks the second window would otherwise sit
on top and real pointer clicks aimed at the first would land on the second.

The suite is X11-specific (it uses `_NET_WM_PID` and `xdotool`); on a nested
server without a window manager it focuses windows with `xdotool windowfocus`
and must not share a display with an unrelated Altrum window. It needs
`xdotool`, `xclip` (optional, for faster typing), `openssl` and either `Xvfb`
or `Xephyr`. In the e2e profiles no window manager exists, so after a native
modal dialog (save/import) closes, the next check refocuses the browser window
explicitly, and the save/import dialogs are located with `xdotool search
--onlyvisible --name …`.

The first run writes a commented default configuration to
`$XDG_CONFIG_HOME/altrum/config.toml` with private permissions (directory
`0700`, file `0600`).

**If `cargo build` fails**, the message says what is missing:

- `rustc 1.xx is not supported ... requires rustc 1.92` — the GTK/WebKit
  bindings Altrum uses need Rust 1.92 or newer. Select a newer toolchain
  (`rustup override set stable`, or put the newer `cargo` first on `PATH`).
- `Package 'webkit2gtk-4.1' was not found` or `Package 'gtk+-3.0' was not
  found` — the GTK 3 and WebKitGTK 4.1 development packages are not visible to
  `pkg-config`. Install them (see above), or point `PKG_CONFIG_PATH` at where
  their `.pc` files live. For a staged sysroot also set `PKG_CONFIG_SYSROOT_DIR`.
  Nothing else in the build is unusual.

Running the prebuilt binary needs none of the development packages — only the
GTK 3 and WebKitGTK 4.1 runtime libraries.

### Environment variables

| Variable | Effect |
|---|---|
| `ALTRUM_NATIVE_DECORATIONS=1` | Ask the window manager for ordinary title bars instead of Altrum's own `[–] [□] [×]` controls. Use this if your compositor does not support the undecorated window's move/resize requests. |
| `ALTRUM_REBUILD=1` | Make `run.sh` rebuild the release binary before launching. |
| `XDG_CONFIG_HOME` | Base for `altrum/config.toml` (written on first run and whenever the settings page, keybinding editor or a palette theme/action saves it). |
| `XDG_DATA_HOME` | Base for the profile under `altrum/`: `session.json` (with `session.json.lock` and `session.json.invalid*` backups), the SQLite database `altrum.db` (history, bookmarks, download history, permission decisions, running instances), the bookmark export `bookmarks.html`, locally generated diagnostic reports (`diagnostics/`), data exports (`exports/`), and WebKit's data directories (`altrum/webkit/{chrome,sites}` and the compiled content-blocker store `altrum/webkit/blocking`). What you *download* goes to the directory you choose or configure, not here. |

## Using Altrum

The window opens at 1280×820 (some window managers add an invisible
frame/shadow margin) and can be resized or maximized, down to 720×480. After a
maximize/unmaximize cycle the window manager picks the restored geometry; on
Cinnamon/Muffin an undecorated Altrum window restored to 1144×761 rather than
its previous size. That is window-manager behaviour, not a Altrum setting.

- **Tabs** live in the strip at the top: click to activate, `[x]` to close,
  `[+]` to open a new tab. The active tab is marked with the accent color.
  Up to 256 tabs can be open; opening more shows a notice instead of silently
  dropping anything.
- **Toolbar**: `[<] [>]` history, `[r]` reload (it becomes `[x]` while loading;
  click it to stop), the omnibox, zoom percentage, `[?]` keyboard help and
  `[::]` menu.
- **Window**: drag the `[a] altrum` brand or the empty part of the tab strip to
  move the window; double-click either to toggle maximize. Drag a window edge
  or corner to resize — all eight edges/corners on the new-tab page, and the
  north/west/east edges and top corners while a site page is showing (the
  south edge belongs to the page). `[–] [□] [×]` minimize, maximize/restore
  and close.
- **Omnibox**: shows the address without credentials and with the full host
  and non-default port (for example `http://127.0.0.1:8766/other.html`).
  Editing (`Ctrl+L`) reveals the complete URL including any user-info so it
  can be inspected or copied.
- **Status line**: loading state, domain (host and port), connection security
  label, engine name and a short key hint.
- **Security labels** in the status line:

  | Label | Meaning |
  |---|---|
  | `local` | Altrum's own new-tab page (`browser://newtab/`). |
  | `blank` | `about:blank`. |
  | `plain` | Unencrypted `http://`. |
  | `https?` | An `https://` address that has not been validated (still loading, or WebKitGTK could not provide certificate information). The scheme alone is never shown as secure. |
  | `tls` | The page loaded over `https://` and WebKitGTK reported a valid certificate chain with no TLS errors. |
  | `tls!` | A certificate/TLS error was reported for this URL. The connection is refused, the engine error page is shown, and the label stays `tls!` while that URL is current. Altrum has no way to bypass certificate errors. |

### Keyboard

These work wherever focus is — inside a page or in the chrome — except while
typing in a text field where the key is an editing key.

| Keys | Action |
|---|---|
| `Ctrl+T` / `Ctrl+Shift+T` | New tab / reopen the most recently closed tab (up to 25) |
| `Ctrl+Shift+N` | New private window (a separate ephemeral process; see [Private windows](#private-windows)) |
| `Ctrl+W` | Close the active tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab in most-recently-used order (set `ctrl_tab_mru = false` for left-to-right) |
| `Ctrl+PageDown` / `Ctrl+PageUp` | Next / previous tab in strip order |
| `Ctrl+L` | Focus the omnibox |
| `Ctrl+F` | Find in page (site tabs only). Pressing it while the find strip is open re-focuses and selects the current query. |
| `Ctrl+R` / `F5` | Reload |
| `Ctrl+Shift+R` / `Ctrl+F5` / `Shift+F5` | Hard reload (bypass cache) |
| `Ctrl+=` (or `Ctrl++`) / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset, 50%–300% |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `Ctrl+P` | Print (opens the system print dialog) |
| `Ctrl+D` | Bookmark the current site page (edits the bookmark if the URL is already saved) |
| `Ctrl+H` | History page |
| `Ctrl+Shift+O` | Bookmarks page |
| `Ctrl+J` | Downloads page |
| `Ctrl+Shift+P` | Command palette |
| `F1` | Keyboard help overlay |
| `Esc` | Close the current overlay, find strip or menu |

These are the built-in defaults. `stop`, `settings`, `about`,
`minimize_window`, `toggle_maximize_window` and `close_window` exist as
actions without a default chord. Every action can be rebound, given
alternatives or disabled in `[keybindings]` or on the settings page — see
[Keybindings](#keybindings). There are no `Ctrl+1`…`Ctrl+9` tab shortcuts.

Overlay keys:

- **Omnibox**: type a URL, internal page (`browser://history/`), search query
  or `host:port/path`; `↑`/`↓` select a suggestion, `Tab` completes, `Enter`
  opens, `Esc` closes. Suggestions are generated locally, in this order: the
  direct address or internal page; a search with the default engine;
  open-tab matches (labelled with the tab's source); bookmarks (up to 6);
  history entries (up to 8). With an empty query all open tabs and the 6 most
  recent history entries are offered. Duplicates are removed by target URL
  (the earlier source wins) and at most 24 rows are shown, each labelled
  with its source (`url`, `altrum`, `search · <engine>`, `tab`, `bookmark`,
  `history`). Bookmark and history matching uses the same local SQLite search
  as their pages (every typed term must appear in the title or address,
  case-insensitive including non-ASCII letters; see [History](#history));
  nothing is sent anywhere to produce suggestions.
- **Find strip**: type to search as you type; `Enter` next match,
  `Shift+Enter` previous, `Esc` closes and removes highlights. Case-insensitive,
  wraps around, capped at 10,000 hits per query shown as `10,000+ matches`.
  WebKit counts asynchronously on the page's main thread, so the strip shows
  `searching…` until the count for the *current* query arrives; results from
  an earlier query or an earlier page are discarded. Closing the strip, closing
  the tab or switching tabs clears the search and its highlights. Leaving a
  page (navigation, back/forward) re-runs the open query on the new document
  and shows its count, or `no matches`.
- **Menu**: `↑`/`↓` and `Enter` (or click); `Esc` closes. Includes new/restore/
  duplicate/pin/move tab, reload, stop, zoom, find, print, bookmark this
  page, history, bookmarks, downloads, command palette, focus address bar,
  settings, keyboard help and about; site-only entries are disabled on
  internal pages.
- **Help**: `Esc` closes. The help overlay is generated from the keymap
  snapshot, so it always shows the current bindings and their alternatives.
- **Website permission prompt**: opens with focus on `[deny]`; `Tab` and
  `Shift+Tab` move between `[allow once]`, `[always allow on this origin]`,
  `[deny]` and `[always deny on this origin]`; `Enter` or a click chooses; `Esc`
  denies this one request without storing anything. See
  [Website permissions](#website-permissions).
- **New tab**: the prompt is focused; type and press `Enter` to navigate or
  search (this includes `browser://history/` and the other internal pages).
  Hints on the page state what the keys do.
- **Bookmark editor** (`Ctrl+D`): `Tab`/`Shift+Tab` move between title, URL,
  folder, tags and the buttons; `Enter` in a field or `[save]` saves,
  `Esc` or `[cancel]` closes without saving.
- **Command palette** (`Ctrl+Shift+P`): see [Command palette](#command-palette).
- **Internal page search boxes** (history, bookmarks): typing filters
  immediately, `Enter` is not needed, `Esc` clears the filter.

## History

- **What is recorded.** Every committed main-frame `http(s)` navigation in a
  normal window is stored in the profile database (`$XDG_DATA_HOME/altrum/altrum.db`) with its
  URL, page title, first and last visit time and visit count. A redirect
  records the page that finally committed, not the intermediate hops; a
  reload, a same-document navigation (fragment, `history.pushState`,
  back/forward) or typing the same address again increments the visit count
  of the existing row instead of adding a new one. The title is refreshed when
  the page changes it while it is the current document.
- **What is not recorded.** `browser://` internal pages, `about:blank` and
  other non-`http(s)` URLs, failed loads, pages whose TLS certificate was
  refused (the `tls!` error page), subframe loads and navigations that never
  commit. Credentials embedded in a URL (`http://user:pass@host/`) are
  stripped before the URL is stored, and a site cannot suppress or forge
  entries: recording happens only in native code on committed main-frame
  loads.
- **The history page** (`Ctrl+H` or `browser://history/`): newest visits
  first (up to 300 rows are rendered), each with title, address, time and
  visit count. The search box filters by title and address: every typed term
  must match (case-insensitive substring), and the query is answered by the
  database, so it searches the whole table, not just the 300 visible rows.
  `[delete]` removes one entry; `[clear all]` (two-step confirm in place)
  empties history. Empty states say whether history is simply empty, no entry
  matches the filter, or storage is unavailable this session.
- **Retention and opt-out.** `[history] retention_days = 90` by default:
  entries whose last visit is older than that many days are pruned at launch
  and whenever the history settings change; `0` keeps entries forever.
  `enabled = false` stops recording new visits and keeps existing entries
  (retention pruning still runs). Both settings are on the settings page.
- **Search behaviour.** Every typed term is lowercased in Rust and matched
  with SQLite `LIKE` `%term%` against a registered SQL function,
  `altrum_fold(title)` / `altrum_fold(url)`, which applies Unicode
  lowercasing to the column (SQLite's own `LIKE` folds ASCII only). So
  `STRAẞE` finds "Straße" and `ПРИВЕТ` finds "привет", and Turkish
  dotted/dotless I follow Unicode's default casing rules; accent folding
  (`e` vs `é`), `ß`/`ss` equivalence, stemming and ranking are not done.
  `%`, `_` and `\` in a term are escaped. Bookmarks fold title, URL,
  folder and tags the same way. Rows are scanned in `last_visit DESC` order
  using the `(scope, last_visit)` index, so a query with matches stops as
  soon as the requested number of rows is found; a query with *no* matches
  scans the whole table and folds every row (see the measurements under
  "Verified in the development environment").
- **Private windows never record history.** The `history` table keeps its
  `scope` column (`normal` for every row Altrum writes; queries, deletes,
  clears and pruning are scoped to it), and recording goes through one
  function in native code. Private windows run in their own OS process that
  never opens history for reading or writing, so nothing viewed privately can
  appear in the history page, omnibox suggestions or retention — see
  [Private windows](#private-windows).

## Bookmarks

- **Adding and editing.** `Ctrl+D` opens the bookmark editor for the active
  site page with the title and address pre-filled; *folder* (`Work/Docs`, `/`
  separates levels) and *tags* (space or comma separated) are optional.
  Saving a URL that is already bookmarked updates that bookmark instead of
  creating a duplicate — URLs are unique in the store, and `Ctrl+D` on a
  bookmarked page pre-fills the editor for that bookmark. The command palette
  has "Bookmark this page…" as well. On internal pages and `about:blank` the
  action is unavailable (disabled in the menu, omitted from the palette).
- **The bookmarks page** (`Ctrl+Shift+O` or `browser://bookmarks/`): rows
  show title, address, folder and tags (up to 300 rendered) with `[edit]` and
  `[delete]`; the search box filters by title, address, folder and tags using
  the same all-terms-must-match rule as history. Editing opens the same
  editor overlay as `Ctrl+D`.
- **Normalisation and limits.** Folder segments are trimmed and capped (48
  characters each, 8 levels, 128 characters total); tags are lowercased,
  de-duplicated and stored space-separated (exported as `TAGS="a,b"`); at
  most 16 tags of 32 characters; title up to 200 characters; URL up to 4096
  characters and `http(s)` only; at most 5000 bookmarks (an import reports how
  many were over the limit).
- **Import and export (Netscape bookmark HTML).** Altrum reads and writes the
  Netscape bookmark file format — `<!DOCTYPE NETSCAPE-Bookmark-file-1>` with
  nested `<DL><DT><H3>` folders and `<DT><A HREF … TAGS="…">` entries — which
  Firefox, Chrome and most bookmark tools also understand.
  - *Export* (command palette → "Export bookmarks (HTML)") writes every
    bookmark, grouped by folder, to `$XDG_DATA_HOME/altrum/bookmarks.html`
    atomically with mode `0600` and shows the path in a notice.
  - *Import* (command palette → "Import bookmarks (HTML)…") opens a native
    file chooser that starts in `$XDG_DATA_HOME/altrum` (where the export
    lands). The parser is tolerant: unknown tags and attributes are skipped,
    malformed entries ignored, only `http(s)` links kept, nested folders
    joined with `/`, up to 4 MiB and 10,000 entries inspected. The import is
    a single transaction: URLs already present are skipped (including
    duplicates inside the file), new ones are added, and the notice reports
    `N added, M already present[, K skipped][, L over the limit]`. A failed
    import changes nothing.
- **Local only.** Bookmarks live only in the local SQLite database: there is
  no account, no cloud sync and no network request involved in saving,
  searching, importing or exporting them. Command palette, menu, page and
  shortcut all call the same native commands.

## Downloads

- **Detection.** Site WebViews are built with Wry's `download-started`
  handler, and WebKit's decide-destination signal is handled for every
  download, so every response WebKit decides to download (an `attachment`
  response, a `Content-Disposition`, an unsupported media type) is routed to
  Altrum. Only `http(s)` URLs are accepted.
- **Destination.** With `[downloads] ask = true` (the default) a native "Save
  download" chooser asks for folder and file name for every download,
  pre-filled with the sanitized suggested name and the configured directory
  and with overwrite confirmation; dismissing it marks the download cancelled
  (`cancelled by user`). With `ask = false` the file is written straight to
  `[downloads] dir` (empty means `~/Downloads`), created if missing, under a
  collision-free name. Both settings are on the settings page.
- **File names.** Only the last component of the server's suggested name is
  used, so `/` and `\` cannot survive; control characters and `: * ? " < > |`
  become `_`; leading/trailing dots and spaces are trimmed; names that are
  empty or reserved become `download` (the extension is kept, at most 16
  characters); the whole name is capped at 200 characters. An existing file is
  never overwritten: when not asking, `report final (1).txt`, ` (2)` … is
  used instead; when asking, the GTK chooser performs its own overwrite
  confirmation and the chosen path is used as-is. The final name is stored in
  the row.
- **The downloads page** (`Ctrl+J` or `browser://downloads/`): newest first
  (up to 300 rows), each row shows the file name, source origin and source
  URL, state (`downloading`, `completed`, `cancelled`, `failed`,
  `interrupted`), a `· not saved to history` marker on rows that exist only in
  memory (see below), progress in bytes (`received / total`, or `received /
  unknown size`, plus per-second speed while running), when it started or
  finished, the final path when completed, and the reason for a failed,
  cancelled or interrupted transfer. Running rows have `[cancel]`; completed
  rows have `[open]` and `[folder]`. The footer says where files are being
  saved and that pause/resume is not supported by WebKitGTK. "Clear finished
  downloads" in the palette removes every non-active row.
- **Cancel, failure and recovery.** `[cancel]` stops the transfer, deletes
  the partial file and records `cancelled`. A transfer that finishes with
  fewer bytes than the advertised `Content-Length`, or whose file is missing
  at the end, is recorded as `failed` with a reason (`transfer interrupted:
  received N of M bytes`, `the file was not written to disk`) and its partial
  file is removed. A destination that cannot be created or written (permission
  denied, parent not a directory, …) is recorded as `failed` with `cannot use
  download folder <dir>: <error>`. Each row records the instance that started
  it (`downloads.owner`). Rows still marked `downloading` whose owning instance
  is no longer alive (a crash, `kill -9`, or an instance that vanished) are
  marked `interrupted` at the next launch with the reason "browser closed
  before the download finished"; a second instance starting while another
  instance is still running does **not** touch that instance's active rows.
  The download table keeps the newest 500 rows (pruned at launch), but rows
  still owned by a live instance are never pruned. A window's registration
  row is removed on a clean exit; its orphaned active downloads are swept
  only after its process is actually gone (see [Data and storage](#data-and-storage)).
- **Ephemeral downloads.** When the database is unavailable this session
  (corrupt, newer, foreign or unopenable) or in a [private window](#private-windows),
  downloads still work: they appear on the downloads page with live progress,
  `[cancel]`, completion/failure state and `[open]`/`[folder]`, but they live in
  memory only, are marked `· not saved to history`, are listed in the settings
  page's download panel as `not saved to history`, and disappear when the
  window closes. They never reach the persistent download table, and native
  commands identify them by negative ids that are only valid for the rows
  currently held in memory. The files themselves are written to disk normally
  and stay there until you delete them.
- **Opening files.** A completed file is opened with the system's default
  handler only when you press `[open]`; `[folder]` asks the file manager to
  show it (`xdg-open` on the containing directory). Altrum never opens, runs
  or executes a download by itself, and never changes a downloaded file's
  executable bits.
- **Pause/resume.** WebKitGTK 2.54.5's download API has no pause or resume
  operation, so no such control is offered; a cancelled or failed download
  has to be started again from the page.

## Internal pages

`browser://newtab/`, `browser://history/`, `browser://bookmarks/`,
`browser://downloads/`, `browser://settings/` and `browser://about/` are
tabs rendered by the privileged chrome document itself. They are views of the
same `browser://newtab/` origin (the `internalPage` field of the snapshot
decides what is shown, and the address bar shows the canonical
`browser://<page>/` URL); nothing is fetched over the network, and internal
tabs are never written to `session.json`. Only the exact forms
`browser://<page>` and `browser://<page>/` are accepted from the address
bar; any other path, query, fragment, port or credentials are rejected.
They can be opened from the address bar (including the new-tab prompt), the
menu, the command palette or their shortcuts (`Ctrl+H`, `Ctrl+Shift+O`,
`Ctrl+J`; settings and about have no default shortcut).

Every page has an empty state, a synchronous render from the snapshot, and
the same terminal cell look and theme variables as the rest of the chrome.
Internal pages never contain page-supplied HTML: every value from the store
is inserted as a text node.

- **history**, **bookmarks**, **downloads**: described above.
- **settings**: described below.
- **about**: Altrum version, engine name, config and data locations, storage
  status (schema version, row counts, or why storage is unavailable or
  read-only), the compiled-in defaults summary and any config warnings.

## Command palette

`Ctrl+Shift+P` opens the palette overlay (also in the menu). Typing filters
the list immediately and locally by fuzzy subsequence matching on title and
category, with keywords (for example "theme", "clear", "history", "download",
"bookmark", "zoom"); `↑`/`↓` move the selection, `Enter` runs the selected
entry, `Esc` closes, and clicking works too. Entries are grouped under their
category headers and show the chord currently bound to the action (from the
same keymap as the shortcut handler, so a rebinding shows up everywhere).

The list is assembled natively for the current state and covers: every open
tab ("Switch to: <title>", the current one marked), new/close/restore tab,
next/previous tab, reload, hard reload, stop, back, forward, find in page,
zoom in/out/reset, print, History, Bookmarks, Downloads, Settings, About
Altrum, Bookmark this page…, Import bookmarks (HTML)…, Export bookmarks
(HTML), Clear all history…, Clear finished downloads, `Theme: <name>` for
every built-in palette (the current one marked), New private window, Artwork:
random mode, Privacy: disable all optional data sharing, Show help, Restore
default settings, Restore default keybindings, and minimize / toggle maximize
/ close window.

Entries that cannot act in the current state are sent with `enabled: false`
and omitted from the list: site-only actions (reload, stop, back/forward,
zoom, find, print, bookmark) on the new-tab and internal pages, "clear
finished downloads" and the storage-backed entries when the database is
unavailable or read-only, "restore closed tab" when the closed-tab stack is
empty, and so on. Choosing an entry executes nothing script-like: the palette
only sends an id from this fixed native list back as `PaletteRun { id }`, and
native code re-validates availability and calls the same handler as the menu
button or shortcut. Destructive entries — "Clear all history…", "Clear
finished downloads", "Restore default settings" and "Restore default
keybindings" — use a two-step confirm inside the palette: the first `Enter`
(or click) arms the entry and the list states what the second one will do; a
second `Enter`/click runs it. Typing in the filter or moving the selection
disarms it, and `Esc` or closing the palette cancels. "Privacy: disable all
optional data sharing" is not destructive (it only turns sharing off) and
runs on the first `Enter`. The history page's `[clear all]`, the settings page's
buttons and the per-row delete buttons use the same two-step confirm in
place. "Restore default settings" keeps keybindings and never removes
bookmarks, downloads, downloaded files or diagnostic reports.

## Settings page

`browser://settings/` edits the running configuration. Each control validates
its value natively before anything is applied or written; an invalid value is
refused with a notice ("setting not changed: …") and the field snaps back to
the current value. A valid change applies immediately to the live browser
(theme, font family/size, layout density, artwork and its mode parameters,
default search engine, session/tab behaviour, history recording and
retention, download directory and ask behaviour, every consent, privacy,
permission and content-blocking switch) and is then written to `$XDG_CONFIG_HOME/altrum/config.toml`
atomically (temporary file + rename, mode `0600`). Nothing in the page
requires a restart. The file is regenerated in a canonical commented TOML
form, so hand-written comments in `config.toml` are not preserved once the
page (or a palette theme) saves; if the write fails, the change is not
applied and the notice says so.

Groups on the page, in order: **appearance** (theme, font family, font size
10–22, density); **artwork and animations** (a prominent live preview of the
selected mode, a search box and category chips, mode cards with static
thumbnails grouped by category, shuffle, on/off, speed, fps, performance
preset, render scale, density, glyph ramp, brightness intensity, accent tint
and accent colour override, reduced-motion policy, amplitude, horizon
position, shuffle-on-launch, the
selected mode's own parameters with a per-mode reset, built-in presets and a
two-step reset of everything — see
[New-tab page and artwork](#new-tab-page-and-artwork));
**search** (default engine among the configured ones); **browsing behavior**
(restore session, Ctrl+Tab MRU order, new-tab focus); **privacy** (history
recording and retention 0–3650 days — changing either prunes immediately;
cookie policy, ITP, clear-on-exit, GPC, DNT, HTTPS-first, WebRTC; a read-only
engine-limits note explaining why DNS prefetching and hyperlink auditing have
no switches; and the outbound-request log); **data sharing
and diagnostics** (the six consent switches with `[disable all optional data
sharing]`, and local diagnostic reports); **website permissions** (eight
global block switches and the stored per-origin decisions with `[revoke]`);
**cookies and storage** (clear cookies / cache / website storage, the stored
site list with per-site delete); **content blocking** (on/off, preset,
category switches, per-site exceptions); **downloads** (ask where to save,
default directory, download history and private downloads); **keybindings**
(see below); and **advanced settings** (export local data, clear local data
by category, restore all settings, file locations). The privacy features are
described under [Privacy and data sharing](#privacy-and-data-sharing) and the
sections that follow it. "[restore all settings]" (two-step confirm) returns
every non-keybinding setting to its built-in default and keeps your
keybindings; "[restore all keybindings]" does the same for keybindings. The
page also shows the storage state when the database could not be opened
(`storage is unavailable this session` / `database is from a newer Altrum —
left untouched, nothing is saved this session`), and the config warnings
banner when the file on disk contained invalid values for other fields.

If `config.toml` cannot be parsed at all, Altrum starts with the built-in
defaults and a warning; the file is left as it is until a setting is saved
from the page. Loading never rewrites the file: an invalid value such as
`size = 99` stays on disk (and is reported as a warning) until the next save,
which writes the validated configuration. Unknown keys and tables are ignored.

## Privacy and data sharing

The privacy features live in `browser://settings/` and are backed by native Rust
(`src/consent.rs`, `src/privacy/`, `src/blocking.rs`, `src/store/`); the chrome
only renders the snapshot and sends validated settings patches or action
ids. The rule behind all of them: you own your data, the default is off or
denied, and nothing claims more protection than it delivers.

- **Consent centre.** "Data sharing and diagnostics" lists six independent
  categories: Anonymous usage statistics, Performance diagnostics, Crash
  reports, Error reports, Feature usage statistics and Remote search
  suggestions. Every one is `false` in a fresh profile (`[consent]` in
  `config.toml`). Each row shows what the category covers, who would receive
  it ("No recipient: Altrum ships no collection service and names no third
  party for this category."), what happens to the data ("Nothing is
  transmitted or retained remotely. Reports you generate stay in your local
  data folder until you delete them."), whether the choice is stored locally,
  and its state: `[disabled]` when off, or `[transmission unavailable]` when on.
- **Nothing is transmitted, by construction.** Altrum implements no
  collection endpoint and names no third party. Enabling a category stores
  your preference locally; the native authorisation call for that category
  then answers "transmission unavailable" rather than "allowed". Turning a
  category off stops anything for it immediately because the check reads the
  current value every time. `[disable all optional data sharing]` (and the
  palette entry "Privacy: disable all optional data sharing") turns every
  category off in one validated save. A missing or unreadable consent
  setting means off. An enabled category is never shown as functional: its
  row says `transmission unavailable: no endpoint exists`.
- **What is never collected.** Browsing history, search queries, bookmarks,
  page content, form input, passwords, cookies or tokens, download contents,
  local file paths or contents, private-window activity and persistent
  advertising identifiers. None of these is a field in any report, export or
  log: a local diagnostic report is built from a fixed struct of
  non-identifying facts, and the outbound log records origins only, never
  paths or queries. Reports and exports written locally are the only
  artifacts, and they leave the machine only if you send them yourself.
- **Local diagnostic reports.** `[generate local report]` writes a scrubbed JSON
  document to `$XDG_DATA_HOME/altrum/diagnostics/` (mode `0600`, atomic write,
  at most 50 kept, oldest removed first). Fields: format version, generation
  time, Altrum version, engine, operating system, theme name, artwork mode,
  font size, layout density, number of open tabs, number of config warnings,
  storage status, whether content blocking is enabled, number of stored
  permission grants, whether history recording is on, whether clear-on-exit
  is on, whether this is a private window, and a fixed note that nothing was
  transmitted. No URLs, titles, queries, paths or identifiers. Each report is
  listed in settings with its contents, can be exported to a readable JSON
  file, and can be deleted individually or all at once (two-step confirm).
- **Outbound network transparency.** The "outbound network transparency"
  panel in the privacy group shows the requests **Altrum's own code** made
  this session, newest first, in memory only (at most 200 entries; never
  written to disk or transmitted; `[clear log]` empties it). Each entry has a
  timestamp, initiator, destination, purpose, data category, context
  (`user` or `background`) and outcome. What is recorded today:
  - opening a search (search engine origin only — never the query terms);
  - opening or navigating to a site page (the target origin only);
  - attempted diagnostic transmissions: there are none, so an enabled
    consent category is recorded with destination "none (no endpoint
    exists)" and outcome "unavailable".

  The panel prints its own blind spots next to the log: WebKitGTK fetches
  every subresource a website requests (scripts, images, frames, fonts,
  XHR/fetch, WebSocket, media) and Altrum has no hook that lists those
  requests; WebKitGTK's own background traffic (safe-browsing checks if a
  distribution enables them, OCSP/CRL certificate checks, media and
  GStreamer plugins) is not visible to Altrum; requests a website makes are
  not initiated by Altrum; and the log is never transmitted and is cleared
  when Altrum exits.

  **Inventory of browser-generated network requests.**

  | Initiator | Destination | When | Data | Background? |
  |---|---|---|---|---|
  | Search navigation (typing a query or choosing a search suggestion) | the configured engine's origin (`[[search.engines]]`) | only when you press `Enter` / click a result | the query, as the page you asked for | no |
  | Page navigation | the address you typed, a bookmark, a history entry or a search result | when you open it | the URL | no |
  | Diagnostics / telemetry / crash / error / feature-usage / suggestion reporting | none — there is no endpoint and no code that sends | never | — | — |
  | Update check, filter-list download, remote artwork or fonts | none — rules are bundled, artwork is local, fonts are local | never | — | — |
  | `xdg-open` for `[open]` / `[folder]` on a download | your desktop's default handler | only when you press the button | the file path | no |

  Local-only operations that never touch the network: omnibox suggestions,
  history and bookmark search, bookmark import/export, settings, command
  palette, diagnostics, content-blocking rules, artwork. See
  [Limitations](#limitations) for what Altrum cannot see or control.

- **Privacy dashboard.** The privacy-related settings groups together show,
  on one page: the consent overview and `[disable all optional data sharing]`;
  the outbound-request log and its notes; local diagnostic reports; stored
  permission decisions; cookie policy, ITP, clear-on-exit and the stored
  website-data list (cookies, cache, local storage, IndexedDB, service
  workers — with sizes and per-site delete); content-blocking status and
  exceptions; download history with the private/ephemeral note; export
  buttons (`[history]`, `[bookmarks]`, `[settings]`, `[permission decisions]`,
  `[diagnostic reports]`); clear-by-category buttons (`[clear history]`,
  `[clear download history]`, `[clear permission decisions]`, `[clear
  diagnostic reports]`); `[restore all settings]`; and the file locations.
- **Exports.** Each export button writes one readable file to
  `$XDG_DATA_HOME/altrum/exports/` (mode `0600`, atomic): history as JSON,
  bookmarks as Netscape HTML (the same format as the palette export, under
  its own timestamped name), settings as TOML, permission decisions as JSON,
  diagnostic reports as one JSON array. Exports contain only the chosen
  category, never cookies, passwords, tokens or private-window activity
  (history export is unavailable in a private window), and are never
  transmitted automatically. Deleting local data does not remove copies you
  already exported, and nothing here can delete anything a remote site holds.
- **Clearing by category.** History, download history, permission decisions
  and diagnostic reports each have their own button (two-step confirm) and
  clear only that category. Bookmarks and downloaded files are never deleted
  by any clear action. Cookies, cache and website storage have their own
  buttons under [Cookies and site data](#cookies-and-site-data).

## Private windows

- **How to open one.** `Ctrl+Shift+N` or the palette entry "New private
  window" launches a second Altrum process with `--private`. The window title
  is `altrum — private`, the tab strip shows a `private` badge and the
  new-tab prompt says `private window · history, cookies and site data are
  not saved · not anonymity`. The opening process starts the child
  detached in its own process group and reaps it when it exits.
- **A separate OS process, not a mode flag.** The private process has its own
  WebKit network process and in-memory session; every site WebView in it is
  created incognito (`with_incognito(true)`), so cookies, cache, local
  storage, IndexedDB and service workers live only in that process's memory
  and are destroyed by the operating system when the window closes. Private
  tabs share that one ephemeral session with each other while the window is
  open. A later private window is a new process with a fresh jar, so it
  cannot see an earlier private window's cookies.
- **What is never written.** No history rows and no history lookups (the
  omnibox does not suggest from history in a private window); no
  `session.json` read or write, so private tabs are never restored and private
  URLs never reach the session file; no instance registration; no
  permission rows; no download-history rows. Pending permission prompts are
  denied when the tab or window closes. "Always allow/deny" answers in a
  private window are kept in memory for that window only and are gone when
  it closes. The settings page marks a private window and disables the
  history export and history clear actions.
- **What does persist.** Files you download are written to disk where you
  saved them (the downloads page labels the rows `· not saved to history` and
  they vanish from the list on close). Bookmarks you add, settings you
  change and exports you make are ordinary local data and persist.
- **Permission decisions and export.** "Always allow/deny" answers given in a
  private window live in memory only. The one export that could turn them
  into persistent data — exporting the permissions list from a private window
  — is refused at first with a notice that names the exact file it would
  create (`…/altrum/exports/permissions-<timestamp>.json`); only a second,
  explicit confirmation writes it, and the file's note and
  `"privateWindow": true` field say where the decisions came from. History
  export is refused outright in a private window.
- **Clear-on-exit** does not apply to private windows — there is nothing on
  disk to clear.
- **Not anonymity.** Websites still see your IP address and anything the
  page or WebKitGTK itself does; network operators and your operating system
  still see your traffic; a private window hides your activity from this
  browser's local storage, not from the network or the machine. Altrum says
  so in the window itself. Closing the window (or killing the process)
  destroys the in-memory session; as with any browser, a crash may leave
  traces in swap or memory dumps outside Altrum's control.

## Website permissions

- **Default deny, ask first.** WebKitGTK permission requests from site pages
  are handled by one native handler. A request for camera, microphone,
  geolocation, notifications, pointer lock, device information (device-info /
  EME-style requests), media keys or any other request type is checked
  against your stored decisions; when there is no stored decision and no
  global block, a prompt overlay opens on that tab with four choices:
  `[allow once]`, `[always allow on this origin]`, `[deny]` and
  `[always deny on this origin]`. Keyboard: the prompt opens on `[deny]`,
  `Tab` / `Shift+Tab` move, `Enter` chooses, `Esc` denies this one request without
  storing anything. A request from a non-`http(s)` origin is denied immediately
  without a prompt.
- **What is stored.** Only "always" choices: the `permissions` table holds
  `origin, kind, decision, updated_at`, where `origin` is the canonical
  `scheme://host[:port]` origin — `http://127.0.0.1:8080` and
  `http://localhost:8080` are different origins, as are `http` and `https` and
  different ports. "Allow once" and one-off "Deny" store nothing.
- **Global blocks.** `[permissions]` has a block switch per category (camera,
  microphone, geolocation, notifications, pointer lock, device info, media
  keys, other). A globally blocked category is denied immediately without a
  prompt and overrides any stored "always allow" for it; the stored decision
  is left untouched, so turning the block off restores the old choice. All
  switches are off by default.
- **Managing decisions.** The "website permissions" group lists every stored
  decision (`<kind> · <origin>`, `[always allow]` or `[always deny]`, when it was
  updated) with `[revoke]`, plus `[clear all permission decisions]` (two-step).
  Revoking affects future requests only: a page that is already using a
  permission keeps it until it reloads. Unanswered prompts are denied when
  the tab or window closes. Pending prompts and their answers never reach
  another tab, and the chrome only receives the request metadata (origin,
  kind) — never page content.
- **Decisions are re-read, never cached across instances.** Before a request
  is decided the native handler re-reads the stored decision for that origin
  and kind from the database. If another instance (or anything else) revokes
  or clears an "always allow" while this window keeps running, the next
  request from that site is not granted and raises a fresh prompt; an
  "always allow" written by another instance is honoured just as promptly,
  without a restart.
- **Prompts are withdrawn on navigation.** An unanswered prompt belongs to
  the document that raised it. When that tab starts loading another page (or
  the tab is closed, the site process terminates, or the prompt's origin is
  replaced), the prompt is removed and the pending request is **denied** —
  never granted — and no decision is stored. The page that asked may see its
  request resolve as `denied` while it is navigating away or closing; an
  answer arriving for a stale prompt is rejected, and a new request gets its
  own prompt.
- **Embedded frames are refused.** WebKitGTK attributes a permission request
  from an iframe to the top-level view and offers no way to learn which frame
  asked. Before any prompt is shown, Altrum probes the committed document in
  an isolated script world for child frames and frame-like elements
  (`iframe`, `frame`, `object`, `embed`, `fencedframe`). If any is present, or
  the probe cannot run, the request is denied immediately with no prompt and
  nothing stored — Altrum does not ask on behalf of an origin it cannot
  identify. A page that changes between the request and the probe's answer
  is denied as well, and so is a page that keeps its main thread blocked so
  the probe cannot answer within 2 seconds. A page without frames is
  unaffected; a page that embeds frames cannot obtain these permissions.
- **Private windows** never store decisions: every "always" answer is
  in-memory for that window and disappears with it, and stored decisions
  from normal windows are not read. A globally blocked category still denies
  without asking.
- **Limits.** At most 16 permission requests may wait for the frame probe or
  for your answer per window, and at most 4 prompts may be queued per tab;
  anything beyond that is denied immediately with a notice. In practice
  WebKitGTK already coalesces concurrent notification requests from one page
  (an eight-request fixture produced seven immediate denials and one prompt),
  so the queue cap is a second line of defence.
  Clipboard access is not covered: WebKitGTK 2.54 exposes no
  permission-request signal for the clipboard, so Altrum cannot prompt for or
  block it and the settings list has no clipboard category. Altrum adds no
  fake per-page permission indicator; the stored decisions are listed in
  settings, and a page can always tell whether its own request was granted.

## Cookies and site data

- **Cookie policy.** `[privacy] cookie_policy` is `block_third_party` (the
  default, used by the Standard and Strict presets), `allow` or `block_all`
  (Maximum), applied to WebKitGTK's cookie manager (accept always / never
  from third parties / never). `itp = true` (default) keeps WebKit's
  Intelligent Tracking Prevention on. Changes apply to the running browser
  immediately.
- **Reporting.** The "cookies and storage" group shows the active policy,
  ITP and clear-on-exit state and a list of sites with stored website data
  (cookies, local storage, IndexedDB, cache, service workers, HSTS, … as
  WebKitGTK reports them) with their size and kinds. The list is read from
  WebKitGTK on demand (`[refresh site list]`).
- **Clearing.** `[clear cookies]` (two-step), `[clear cache]` and `[clear website
  storage]` (two-step, covers local storage, IndexedDB, service workers and
  similar) clear only their own category; `[delete]` next to a site (two-step)
  removes all stored data for that site and nothing else. Clearing cookies or
  site data signs you out of sites and can remove their local data. It never
  deletes bookmarks, downloaded files or download history.
- **Clear on exit.** `privacy.clear_on_exit = true` clears cookies, cache and
  website storage when the **last normal window using the profile** closes
  through the normal close path (`[×]`, the window manager's close action,
  closing the window from the palette), before the process exits. Every
  normal instance holds a shared `flock` on `data/altrum/exit-lock`; a close
  is serialised by `exit-close.gate`. A window that closes while another
  normal window is still open does **not** clear data that window is still
  using: it records `data/altrum/clear-on-exit.pending` and exits. The last
  normal window sees its own setting or that marker, clears, removes the
  marker and then exits (new instances wait on the lock until then). If
  WebKitGTK reports a failed clear, or the marker cannot be written or the
  coordination locks cannot be checked, the window stays open with a notice;
  a failed clear re-joins the normal-instance set and leaves the marker so
  the next close retries. It only works for a graceful close: `SIGTERM`,
  `SIGKILL` or a crash cannot run it (a crash leaves the marker for the next
  last-window close). Private windows never take part in this coordination
  and are unaffected (nothing is on disk). The setting is off in Standard and
  on in Strict and Maximum.
- **Download history is not files.** Clearing download history removes rows
  only; downloaded files stay on disk until you delete them. Clearing
  history never touches bookmarks.
- **Limits.** WebKitGTK exposes one cookie accept policy per cookie manager
  and no per-origin cookie rule API, so per-site exceptions to the cookie
  policy are not offered; content-blocking exceptions and permission
  decisions are per-origin. Deleting `$XDG_DATA_HOME/altrum/webkit/` by hand
  resets all normal-window site data as well.

## Content blocking

- **Local rules, bundled.** `[content_blocking]` compiles a WebKitGTK content
  filter (JSON rules) from host lists that ship inside Altrum — nothing is
  downloaded to build or update them, there is no update check and no remote
  list. Each network rule blocks an exact host or any subdomain of it over
  `http`/`https`, with an optional path prefix. Rules are generated in
  `src/blocking.rs` and installed with WebKitGTK's user-content-filter store
  under `$XDG_DATA_HOME/altrum/webkit/blocking` (filter identifier
  `altrum-blocking`); they are recompiled only when the compiled plan actually
  changes.
- **Presets and categories.** Four categories: analytics and trackers (38
  bundled hosts), advertising (41 hosts), vendor telemetry (21 hosts) and
  social widgets (13 hosts plus 5 host-and-path rules such as
  `facebook.com/tr` or `google.com/js/plusone`, 18 rules in all).
  `preset = "standard"` (the default) blocks trackers, ads and telemetry —
  100 rules; `strict` blocks all four — 118 rules; `custom` uses the
  individual `block_trackers`,
  `block_ads`, `block_telemetry` and `block_social` switches. Changing any
  category switch in the settings panel switches the preset to `custom`.
  `enabled = false` removes the filter entirely.
- **Exceptions.** Up to 256 per-site exceptions (host names or `http(s)`
  addresses, normalised to a host) on which blocking is not applied at all.
  Add with `[add exception]`, remove with `[remove]`.
- **What the panel claims.** The "blocking status" panel is derived from the
  plan that is actually compiled and in effect: `off — no filter is
  applied`, `active · N local rules compiled`, or `selected but not
  compiled — no rules are being applied`; each category shows whether it
  is `[blocked]` or `[not active]` under the current preset, and how many
  local rules it contributes. If a requested change fails to compile, the
  previous rules stay in effect and the note says exactly that ("The previous
  rules are still in effect (N local rules, preset “X”); the requested preset
  “Y” is not applied."). When nothing is compiled the panel says "No rules
  are in effect." — a configured switch is never shown as protection that is
  not active.
- **No blocked counts.** WebKitGTK's content blocker does not report how many
  requests it blocked per site, so Altrum shows no blocked counters rather
  than estimates.
- **Trade-offs and limits.** `standard` can break sites whose sign-in, video
  or comment widgets are embedded from a blocked host; `strict` adds social
  widgets, so social login buttons and embeds are more likely to fail — use
  an exception for those sites. First-party content, inline scripts and
  resources served from the site's own host are not affected: this is
  host-based network blocking, not cosmetic filtering or scriptlet
  injection. Bundled hosts are a curated set extended by hand in Phase 3.1
  (from 30/39 rules to 100/118) and checked by a unit test — no host appears
  in two categories, every entry is a plain lower-case host name or
  host-and-path prefix, and each category has at least 12 rules. No
  third-party or licensed filter list was downloaded, imported or bundled,
  there is no list update mechanism, and the lists are not comprehensive.
  WebKitGTK does not report how many requests a content blocker stopped, so
  Altrum shows no blocked count.

## Privacy signals and connection controls

| Setting (`[privacy]`) | What Altrum does | Honest status |
|---|---|---|
| `gpc` (default `true` in every preset) | Injects a script at document start setting `navigator.globalPrivacyControl = true` on site pages. | A JavaScript-level signal. WebKitGTK has no API to add a `Sec-GPC` HTTP header, so sites that only read the header do not see it, and a site may ignore either. Not a guarantee. |
| `dnt` (default `false`; `true` in Strict and Maximum) | The same script sets `navigator.doNotTrack = "1"` and `window.doNotTrack = "1"`. | Same limits: no `DNT` HTTP header is sent; a signal, not a guarantee. |
| `https_first` (default `true` in every preset) | A typed `http://` address is tried as `https://` first; the original is kept and retried only if the HTTPS load fails for a non-certificate reason. | A certificate/TLS error is never downgraded to `http`; the error page and `tls!` label stay. HTTPS-first is a preference, not a guarantee for links a site follows or for `http` loads that succeed only insecurely. |
| `webrtc` (default `true`; `false` in Strict and Maximum) | `false` disables WebRTC in WebKitGTK entirely. | Video-call sites stop working; WebRTC is not a leak by itself when enabled. |

**DNS prefetching and hyperlink auditing have no setting here.** Those two
switches were removed in Phase 5.1 because WebKitGTK ignores them:

- `enable-dns-prefetching` is deprecated since WebKitGTK 2.48 and does
  nothing; its getter always reports `FALSE`.
- `enable-hyperlink-auditing` is deprecated since WebKitGTK 2.50 and does
  nothing; auditing is always enabled. On WebKitGTK 2.54.5 a click on a
  `<a ping>` link sent its `POST` even when the old config said
  `hyperlink_auditing = false`.

Old config files that still contain `dns_prefetch` or `hyperlink_auditing`
load normally with a warning; the keys are ignored and not written on the
next save. Settings → Privacy shows a read-only "engine limits" block
instead of switches that would do nothing.

Not offered, because WebKitGTK 2.54 exposes no API Altrum can use to
enforce them (and they are not shown as toggles): a default referrer policy,
DNS-over-HTTPS or other encrypted-DNS controls (WebKitGTK uses the system
resolver), speculative-loading or prefetch controls, automatic website
connection rules, and third-party resource restrictions beyond the cookie
policy and content blocking. Cookies set by pages can be inspected and
deleted as described above.

## Keybindings

All browser shortcuts come from one native registry (`src/app/keys.rs`); the
chrome UI, keyboard help overlay, menu labels, command palette, the GDK key
handler on site WebViews and the settings page read the same compiled table.
The UI never hard-codes a chord.

Defaults are listed under [Keyboard](#keyboard). The remaining actions —
`stop`, `settings`, `about`, `minimize_window`, `toggle_maximize_window`,
`close_window` — have no default binding but can be bound.

Keybindings are configured in the `[keybindings]` table of `config.toml`
(action id = one chord string or a list of chords) or on the settings page:

```toml
[keybindings]
find = ["Ctrl+Shift+F", "F3"]      # alternatives; the first is shown in help and menus
bookmarks = ["Ctrl+D"]             # takes Ctrl+D away from bookmark_current
downloads = []                     # [] disables the action
history = "F3"                     # a single string is accepted too
```

- **Action ids** are the `Action::id()` names: `new_tab`, `new_private_window`,
  `close_tab`,
  `restore_tab`, `focus_omnibox`, `next_tab`, `previous_tab`,
  `next_tab_linear`, `previous_tab_linear`, `reload`, `hard_reload`, `back`,
  `forward`, `stop`, `zoom_in`, `zoom_out`, `zoom_reset`, `find`, `print`,
  `help`, `command_palette`, `bookmark_current`, `history`, `bookmarks`,
  `downloads`, `settings`, `about`, `minimize_window`,
  `toggle_maximize_window`, `close_window`. Unknown ids and unparsable
  chords are reported as config warnings and ignored; an action listed with
  an empty list is disabled.
- **Chord syntax.** Modifiers `Ctrl`, `Shift`, `Alt` (any order, joined with
  `+`) plus a key: a letter or digit, an F-key `F1`–`F12`, or a named key
  (`Tab`, `BackTab`, `Space`, `Enter`, `Esc`, `PageUp`, `PageDown`, `Home`,
  `End`, `Up`, `Down`, `Left`, `Right`, `Delete`, `Backspace`, `Insert`,
  `Comma`, punctuation, …). A non-F-key chord needs `Ctrl` or `Alt`, so
  plain typing keys cannot be bound and text editing inside fields is never
  intercepted. Up to 8 chords per action, 48 characters each.
- **Conflicts.** In `config.toml`, overrides are claimed first in file
  order; a later override using the same chord is dropped with a warning. An
  override also displaces another action's *default* binding for that chord
  (the displaced default is dropped with a warning — that is how
  `bookmarks = ["Ctrl+D"]` removes `Ctrl+D` from `bookmark_current`), while
  default bindings never displace one another. On the settings page a chord
  already used by another action is rejected outright ("shortcut not
  changed: … is already used by …") and nothing is saved. Every warning is
  listed in the `config warnings (N)` banner.
- **Settings page.** Each action shows its current chords and its defaults in
  a text field (chords separated by commas); `Enter` or `[set]` submits it,
  clearing the field disables the action, and `[restore all keybindings]`
  returns every override to the defaults. Saving updates the live registry
  first (so the next keypress already uses the new binding) and then writes
  `config.toml`; if the file cannot be saved the registry is rolled back to
  the saved configuration and a notice is shown. Overrides added in
  `config.toml` by hand are read at launch; unknown action ids and invalid
  chords are reported as warnings and skipped.
- **Single source of truth.** Site WebViews receive a GDK key handler that
  asks the native registry; the chrome receives the compiled `keymap` in
  every snapshot and only checks modifier/key facts against it; the help
  overlay, status hints, menu and palette labels all read that keymap.
  Rebinding or disabling an action therefore updates every surface at once.

## New-tab page and artwork

The new-tab page shows the prompt, honest key hints and locally generated ASCII
artwork. Every frame is produced in the chrome document from a character grid
painted onto one Canvas 2D surface — there are no images, no extra fonts, no
runtime network requests and no third-party art or code in the renderer. The
grid is regenerated for the current stage size, so resizing the window or
changing interface density re-lays the field out at the new cell count; the
artwork is never stretched or clipped.

### Modes

Twenty-six modes are grouped into five categories. All ids from earlier phases
still exist; `static` remains the non-animating placeholder and is never picked
by shuffle. Twenty-five modes carry 26 bounded parameters between them
(`static` has none), stored in `[artwork.params]`.

| Mode | Category | What it draws | Parameter (range, default) |
| --- | --- | --- | --- |
| `torus` | 3D forms | Ray-marched 3D torus with diffuse, specular and rim lighting. | `twist` tumble speed 0.3–2.5 (1.0) |
| `tunnel` | 3D forms | Perspective rings and spokes rushing outward from a bright core. | `depth` 0.3–2.5 (1.0) |
| `wireframe` | 3D forms | Nested solids tumbling in perspective with depth-shaded, dashed back edges. | `solids` 1–3 (2) |
| `sphere` | 3D forms | Ray-traced glossy spheres drifting over a moving perspective grid. | `count` 2–6 (4) |
| `horizon` | Landscapes | Layered mountain ranges under a low sun, with ridge parallax, haze and drifting cloud. | `mist` haze 0–2 (1.0) |
| `waves` | Landscapes | Layered rolling swells with bright foam crests. | `frequency` 0.3–3 (1.0) |
| `terrain` | Landscapes | Perspective flyover of a procedural mountain terrain with lit ridges. | `roughness` 0.2–2.5 (1.0) |
| `rain` | Landscapes | Slanted depth rain over a rooftop skyline with ripples spreading in a puddle. | `slant` 0–2 (0.5) |
| `fire` | Landscapes | Simulated heat flow forming licking flames and a glowing core. | `heat` 0.3–2 (1.0) |
| `aurora` | Landscapes | Layered curtains of light folding across a starry sky above dark ridges. | `curtain` width 0.3–2 (1.0) |
| `ocean` | Landscapes | Perspective ocean swell with foam crests and a sun glitter path. | `swell` 0.3–2 (1.0) |
| `city` | Landscapes | Layered night skyline with lit windows and shimmering harbour reflections. | `height` skyline 0.4–1.8 (1.0) |
| `stars` | Cosmos | Milky Way haze with parallax star layers and soft twinkle. | `twinkle` 0.2–2 (1.0) |
| `hyperspace` | Cosmos | Perspective star streaks accelerating out from a glowing vanishing point. | `stretch` 0.4–3 (1.0) |
| `vortex` | Cosmos | Tilted spiral arms and orbiting particles falling into a glowing accretion ring. | `twist` 0.3–2.5 (1.0) |
| `orbit` | Cosmos | Tilted ellipses around a glowing sun with planets, trailing arcs and moons. | `tilt` 0.2–2 (1.0) |
| `radar` | Systems | Pixel-round scope with range rings, a rotating sweep beam and fading contacts. | `sweep` 0.3–2.5 (1.0) |
| `matrix` | Systems | Falling glyph columns with flickering ramp characters and bright leading heads. | `fall` 0.2–3 (1.0) |
| `life` | Systems | Conway's Game of Life with fading trails, reseeding when it settles. | `density` 0.1–0.9 (0.3) |
| `pipes` | Systems | Box-drawing pipes that wander, turn, wrap and split across the terminal. | `count` 1–6 (3); `turns` 0.05–0.55 (0.28) |
| `aquarium` | Systems | Fish, a shark, swaying seaweed and rising bubbles above a dune sand bed. | `fish` 3–18 (9) |
| `static` | Patterns | Still zone-plate test card on a terminal grid. Never animates. | — |
| `plasma` | Patterns | Interfering wave field with bright contour bands drifting through it. | `scale` 0.3–3 (1.0) |
| `glitch` | Patterns | Torn slices, inverted datamosh bands and travelling scanline corruption. | `chaos` 0.2–2 (1.0) |
| `fractal` | Patterns | Breathing, drifting Mandelbrot set shaded with bright escape bands. | `zoom` 0.4–2 (1.0) |
| `moire` | Patterns | Drifting ring gratings and a rotating line grating that beat into moiré bands. | `interference` 0.3–2 (1.0) |

### How the renderer works

Phase 3.1 replaced the ad-hoc field functions with one small software-rendering
layer in `app.js` ("framebuffer"); each mode is a draw function that writes
into it. Phase 4 rebuilt how a finished framebuffer reaches the canvas: each
unique glyph/colour/size tile is rasterised once into a cached tile store,
a frame copies tile rows into a single 32-bit `Uint32Array` and issues one
`putImageData`, and a drift-corrected timer drives the animation. See
[docs/ARTWORK-REFERENCES.md](ARTWORK-REFERENCES.md) for the references
studied and what was adapted (ideas and techniques, reimplemented
independently; no third-party artwork, code or assets are bundled) and
[docs/PERFORMANCE.md](PERFORMANCE.md) for the measurements.

- **Character cells, not square pixels.** A monospace cell is about twice as
  tall as it is wide. The framebuffer exposes the grid's real pixel aspect
  (`pixAspect`, from the measured cell width and height) and the modes use it
  whenever they project geometry, so a circle in the field stays round on
  screen and vertical distances are not compressed relative to horizontal
  ones.
- **Glyph ramp and brightness.** Each cell stores a brightness. The glyph is
  chosen from the configured ramp by brightness and the colour from a small
  palette of tiers (background, dim, body, bright, accent) derived from the
  theme colours, the accent setting and `accent_color`. `intensity`
  (0.4–1.6) scales brightness before both choices, so it brightens glyphs and
  pushes more cells into accent tiers at the same time.
- **Technique families.** The modes use several independent approaches:
  ray-marched signed-distance lighting (torus, spheres), perspective
  projection with z-sorted or z-buffered geometry (wireframe, tunnel, orbit,
  city, pipes in 2D), height-field terrain (horizon, terrain, ocean, waves),
  particle systems (vortex, rain, aquarium, hyperspace), reaction/flow
  simulation (fire, matrix), cellular automata (life), escape-time fractals
  (fractal) and analytic patterns (plasma, moiré, radar, static).
- **Sparse output.** Cells below a visibility threshold stay blank and stay a
  background colour in the framebuffer, so nothing is drawn for them.
- **Cached glyph tiles.** Phase 4 rasterises each glyph needed by the grid
  once per colour tier and device-pixel size (via an offscreen glyph canvas)
  into a per-glyph tile store; the cache is keyed by ramp, palette, font and
  cell size and rebuilt only when one of those changes. Composing a frame
  copies the tile rows of lit cells into the framebuffer — no text shaping or
  `fillText` calls per cell or per run.
- **One canvas, DPR-aware and optionally scaled.** A single canvas fills the
  stage; its backing store matches `devicePixelRatio` and the active render
  scale (1.0 by default, 0.5 in low-power mode, `render_scale` in custom
  mode) and is only resized when the cell grid or the scale changes. When the
  scale is below 1 the CSS size is unchanged and the browser upscales the
  buffer with `image-rendering: pixelated`, keeping the blocky terminal look.
  Font size is derived from the measured cell so glyphs sit inside their
  cells on HiDPI and at every window size.

### Choosing a mode (`browser://settings/` → "artwork and animations")

- **Cards in categories.** Every mode is a card with a static thumbnail
  (painted once from a short warm-up of the real renderer at 56×15 cells — no
  timer is started for thumbnails), its name, its one-line description and a
  category label; the selected card is outlined and marked `[x]`. Choosing a
  card applies the mode immediately, saves the config and updates the live
  preview.
- **Filter, search, count.** A chip row `[all] [3d forms] [landscapes]
  [cosmos] [systems] [patterns]` filters the grid, a search box matches
  mode names and descriptions, and a live count reads "N of 26 modes".
- **Live preview.** Above the grid, a larger panel (a `live preview` badge,
  the mode's name and category, its description, a 880×300 canvas drawing
  92×22 cells) animates only the selected mode with its current settings,
  theme and parameter values, at no more than 12 fps. It is the only artwork
  animation running while settings are open — the new-tab stage is hidden and
  paused, and thumbnails never animate. It stops when the settings page is
  left, the document is hidden, artwork is disabled, or the mode is paused
  (see "When it animates").
- **Per-mode parameters.** The selected mode's own parameters appear as bounded
  number fields with its label, min, max and step (`[reset <Label>
  parameters]` writes the defaults for that mode only). Changes apply to the
  preview and the new-tab artwork at once and are saved through the validated
  settings patch; an out-of-range value is rejected and the field snaps back.
- **Global controls.** Artwork on/off, speed, frame rate, sampling density,
  glyph ramp, brightness intensity, accent on/off, accent colour override
  (`#rrggbb`, empty = theme accent), **performance preset** (quality /
  balanced / low-power / custom), **render scale** (0.5–1.0, used by custom),
  reduced-motion policy, vertical amplitude, horizon position, shuffle on
  launch and the four artwork presets
  (**Terminal**: matrix, 0.8, 12 fps; **Neon**: tunnel, 1.5, density 1.4,
  18 fps; **Minimal**: rain, 0.6, density 0.7, 10 fps, no accent; **Chaos**:
  glitch, 2.0, density 1.5, 24 fps), plus `[shuffle random mode]` and the
  two-step `[reset artwork to defaults]`.
- **Shuffle.** `[shuffle random mode]` and the palette entry "Artwork: random
  mode" (`ArtworkRandom`) pick a different animated mode (never `static`,
  never the current one) and save it. `shuffle_on_launch = true` asks native
  for the same random pick once, when a window's first state arrives.
- **Disabling.** `artwork.enabled = false` (the artwork switch in settings)
  removes the renderer from the new-tab page and shows a plain page without a
  canvas; the same switch is in `config.toml`.

The mode list, categories, parameter bounds and defaults, presets and shuffle
rule come from one native table (`src/artwork.rs`) that also validates the
config and feeds the picker snapshot, so the UI cannot offer a mode or value
the config layer would reject. A config without the new keys keeps working
(missing keys take their defaults); invalid values are never written back
until something triggers a save, and then they are replaced by defaults (see
"Configuration").

### When it animates

- The new-tab timer runs only while the new-tab page is the active tab, no
  overlay is open, the settings page is not showing, and the chrome document is
  visible (`document.hidden` is false). Switching to a site tab, opening the
  omnibox, menu, palette, bookmark editor or help overlay, viewing settings, or
  minimizing the window stops the timer; coming back restarts it.
- `prefers-reduced-motion: reduce` is honoured according to
  `artwork.reduced_motion`: `pause` (default) freezes on one still frame,
  `slow` runs at 35 % speed and at most 6 fps, `ignore` animates normally.
  The status line and picker badge say which state is in effect.
- `mode = "static"`, `speed <= 0`, or `fps <= 1` render one frozen frame.
- The frame rate while animating is `min(fps, 30)` for quality, balanced and
  custom and `min(fps, 6)` for low-power; the default `fps` is 12. With the
  **balanced** (default) and **low-power** presets an adaptive controller
  watches an 8-sample moving average of frame work against half the frame
  interval and multiplies the rate by 0.75, 0.5 and 0.35 (never below 2 fps)
  when frames run late, walking it back after 60 calm samples. Quality and
  custom never adjust themselves. Each frame reuses the existing cell buffers
  and the single canvas; no DOM is built or changed per frame.

### Cost

Phase 4 measured the renderer with two release binaries built from the same
source and differing only in the artwork runtime, run interleaved on the
4-core development VM with software WebKitGTK (no GPU, nested Xephyr
1400×1000, default 1280×820 window), 4 s settle then 10 s of CPU time for the
browser process tree, as percent of one core. Full tables, conditions and
caveats are in [docs/PERFORMANCE.md](PERFORMANCE.md).

- **Default preset (balanced), 25 animated modes:** median **32.88 % → 22.95 %**
  (−30.2 %), mean 32.32 % → 22.90 % (−29.2 %); per-mode median −28.9 %.
  Ten of 25 modes improve by 30 % or more. Best: `matrix` −44.2 %, `moire`
  −40.0 %; weakest: **`torus` −2.9 %**, `aurora` −18.3 %, `pipes` −20.4 %.
- **Low-power preset** (12 representative modes, 6 fps cap, half-resolution
  pixelated buffer, adaptive): 11.3–20.1 % of one core, **−42 to −69 %**
  against the old renderer (median −55.7 %). This is the preset that delivers
  the 30–50 % target comfortably, at visibly lower resolution and frame rate.
- **Idle:** artwork disabled or `static` on a mapped window was 2.4–2.8 % of
  one core (the same idle browser cost as before); an unmapped (hidden)
  window dropped the `horizon` animation from about 24.6 % to 0.12 % and
  resumed at 24.5 % when shown again.
- The old figures (Phase 3/3.1: 22.8–41.4 %, median 31.5 % over 11 modes under
  higher load) were re-measured under the same conditions rather than compared
  across sessions.

The honest summary: the default look costs about 29–30 % less CPU than
before — the bottom of the 30–50 % goal — and `torus` in balanced mode is
barely cheaper because its cost is the ray-marched maths per frame, not
painting. Frame rate is the dominant lever (halving resolution at the same
frame rate bought only about 4 % on `ocean` in an earlier sample), which is
why the low-power preset combines both. On a slower machine, switch artwork
off (`artwork.enabled = false`), pick `static`, freeze it with
`artwork.speed = 0.0`, choose `low_power`, or lower `fps` / `density`.

## Configuration

Altrum's configuration is `$XDG_CONFIG_HOME/altrum/config.toml` (usually
`~/.config/altrum/config.toml`), created on first run with every option and
comments. There are two ways to change it: the
[settings page](#settings-page) (`browser://settings/`), which validates each
value, applies it to the running browser and saves the file atomically; or
editing the file by hand, which is read at launch (restart to pick up hand
edits). The block below is exactly what a first run writes (it is generated from
`src/config/default.toml`); every key in it can also be changed from the
settings page.

```toml
# Altrum configuration
# Location: $XDG_CONFIG_HOME/altrum/config.toml (usually ~/.config/altrum/config.toml)
# Restart Altrum after editing. Unknown keys are ignored; invalid values are
# reported inside the new-tab page and replaced with defaults.

[theme]
# Built-in palettes: carbon (default), mono, amber, phosphor, ansi, paper.
# Any color below may be overridden with #rrggbb.
name = "carbon"
# accent = "#e3b05a"
# background = "#090909"
# panel = "#101010"
# border = "#252525"
# text = "#e9e7e1"
# muted = "#8f8d86"
# dim = "#5f5e59"
# accent_soft = "#3a2c14"
# selection_bg = "#e3b05a"
# selection_fg = "#0b0b0b"

[typography]
# Any locally installed monospaced family. No fonts are downloaded.
family = "DejaVu Sans Mono"
# 10..22
size = 13
# compact | comfortable | roomy
density = "comfortable"

[artwork]
# Show the generated artwork behind the new-tab page. false disables it entirely.
enabled = true
# Twenty-six built-in modes, grouped in the settings picker by category:
#   3D forms    torus, tunnel, wireframe, sphere
#   Landscapes  horizon, waves, terrain, rain, fire, aurora, ocean, city
#   Cosmos      stars, hyperspace, vortex, orbit
#   Systems     radar, matrix, life, pipes, aquarium
#   Patterns    static, plasma, glitch, fractal, moire
mode = "horizon"
# Animation speed multiplier. 0.0 freezes the animation completely.
speed = 1.0
# Sampling density, 0.3..2.5. Higher values use more character cells.
density = 1.0
# Dark-to-bright character ramp, 2..32 characters.
glyphs = " .:-=+*#%@"
# Glyph-brightness / colour-intensity multiplier, 0.4..1.6. Higher values
# promote cells into brighter ramp glyphs and lighter colour tiers.
intensity = 1.0
# Highlight the brightest cells with the accent colour.
accent = true
# Optional accent override as "#rrggbb"; leave empty to use the theme accent.
accent_color = ""
# Animation frame rate limit, 1..30. 1 keeps a still frame.
fps = 12
# Performance preset for the new-tab animation:
#   "quality"   - your frame rate and full resolution, never adjusted
#   "balanced"  - full resolution; lowers the frame rate if frames run late (default)
#   "low_power" - at most 6 fps, half-resolution render buffer, adaptive
#   "custom"    - your frame rate and render_scale, never adjusted
performance = "balanced"
# Render buffer resolution for the "custom" preset, 0.5..1.0 (fraction of
# device pixels). Ignored by the other presets.
render_scale = 1.0
# What to do when the system asks for reduced motion:
#   "pause"  - freeze on a still frame (default)
#   "slow"   - run at 35% speed and at most 6 fps
#   "ignore" - animate normally
reduced_motion = "pause"
# Vertical span of the generated field, 10..60 percent of the stage.
amplitude_pct = 34
# Horizon position from the top of the stage, 20..80 percent.
horizon_pct = 63
# Pick a random animated mode each time Altrum starts (Static is never chosen).
shuffle_on_launch = false
# Mode-specific parameters live in [artwork.params], keyed "<mode>.<param>".
# Every mode and its parameters are validated on load and on update.

[search]
default_engine = "DuckDuckGo"
# Phase 1 suggestions are generated locally (URL/search + open tabs) and never
# leave the machine. Only "local" is accepted.
suggestions = "local"

# Templates must be http(s) URLs containing {query}. Suggestions are always
# generated locally; Altrum does not contact a remote suggestion service.
[[search.engines]]
name = "DuckDuckGo"
template = "https://duckduckgo.com/?q={query}"

[[search.engines]]
name = "Google"
template = "https://www.google.com/search?q={query}"

[[search.engines]]
name = "Wikipedia"
template = "https://en.wikipedia.org/w/index.php?search={query}"

[[search.engines]]
name = "MDN"
template = "https://developer.mozilla.org/en-US/search?q={query}"

[behavior]
# Reopen the previous http(s) tabs on launch. Internal pages and about:blank
# are never restored.
restore_session = true
# Ctrl+Tab walks tabs in most-recently-used order. Set false for left-to-right.
ctrl_tab_mru = true
# Move keyboard focus into the new-tab prompt when a new tab opens.
new_tab_focus = true

[history]
# Record committed http(s) pages you visit. Turning this off stops new visits
# from being recorded; existing history stays until you clear it.
enabled = true
# Delete visits older than this many days (0 keeps them forever). 0..3650.
retention_days = 90

[downloads]
# Where downloads are saved. Empty means the default (~/Downloads). An absolute
# path or a path starting with ~/ is accepted.
dir = ""
# true  -> ask for a destination for every download (native file chooser)
# false -> save straight to `dir` with a collision-free, sanitized name
ask = true

[artwork.params]
# Mode-specific parameters, keyed "<mode>.<parameter>" (for example
# "matrix.fall" = 1.0). Bound and default values are listed in the artwork
# picker in browser://settings.

[consent]
# Optional data sharing; every category is OFF by default and each is
# independent. Altrum has no collection endpoint: enabling a category only
# records your preference locally and still transmits nothing.
usage_stats = false
performance_diagnostics = false
crash_reports = false
error_reports = false
feature_usage = false
remote_suggestions = false

[privacy]
# Preset label: standard | strict | maximum | custom. It records which named
# starting point was chosen; the individual values below are what Altrum
# enforces. Changing any value on its own relabels the preset "custom".
#   standard: block third-party cookies and cross-site tracking data, send
#             Global Privacy Control, try HTTPS first, keep WebRTC on
#   strict:   standard, plus Do Not Track, clear cookies/cache/site storage on
#             exit, and WebRTC off
#   maximum:  strict, plus reject all website cookies
# A preset only changes the fields in this section; it never changes tracking
# protection or website permissions. Existing files keep their own values.
preset = "standard"
# allow | block_third_party | block_all
cookie_policy = "block_third_party"
# Intelligent Tracking Prevention (WebKitGTK).
itp = true
# Clear cookies, cache and website storage when the normal window closes.
clear_on_exit = false
# Global Privacy Control and Do Not Track are JavaScript-level signals only;
# WebKitGTK cannot add them as HTTP request headers, so they are not guarantees.
# GPC is on by default; DNT is a separate choice and off unless you turn it on.
gpc = true
dnt = false
# false disables WebRTC entirely.
webrtc = true
# DNS prefetching and hyperlink auditing have no switches here: the matching
# WebKitGTK settings are deprecated no-ops in the engine versions Altrum uses
# (DNS prefetching since 2.48, hyperlink auditing since 2.50; WebKitGTK always
# enables auditing). Older files that still contain dns_prefetch or
# hyperlink_auditing load normally; those keys are ignored and not rewritten.
# Try https:// first for typed http:// addresses. Never downgrades on a TLS
# error, and is skipped for local/private network hosts (localhost, .local,
# loopback and private address ranges).
https_first = true

[permissions]
# Website permission requests ask first by default and are denied when the
# prompt is dismissed. A block below denies that category without asking.
block_camera = false
block_microphone = false
block_geolocation = false
block_notifications = false
block_pointer_lock = false
block_device_info = false
block_media_keys = false
block_other = false

[content_blocking]
# Local WebKitGTK content filtering with rules bundled in Altrum (no list
# downloads). standard = trackers + ads + telemetry, strict = all categories,
# custom = the individual switches below.
enabled = true
preset = "standard"
block_trackers = true
block_ads = true
block_telemetry = true
block_social = false
# Page hosts that keep full functionality (for example "example.com").
exceptions = []
```

**How the file is checked.** Invalid values in a hand-edited file never stop
Altrum: each invalid value is replaced by its default (or, for
`[[search.engines]]`, skipped) and listed in a `config warnings (N)` banner on
the new-tab page and the settings page. Loading never rewrites the file, so
the invalid text stays on disk until something saves; the next save from the
settings page or a palette action writes the validated configuration.
`suggestions` set to anything other than `"local"` produces a warning and is
ignored — there is no remote suggestions transport. `[artwork.params]` accepts
only `<mode>.<parameter>` keys from the native artwork table with numeric
values inside their bounds (at most 64 keys); an unknown mode, parameter or an
out-of-range value is reported as a config warning and ignored. The
`[consent]`, `[privacy]`, `[permissions]` and `[content_blocking]` tables are
optional in a hand-written file: missing keys take the defaults shown above,
and invalid values are replaced with them with a warning (booleans are
strict, enums such as `cookie_policy` or `preset` must be one of the listed
values). Content-blocking exceptions must be host names or `http(s)`
addresses (at most 256). Unknown keys and misnamed tables are ignored.
`preset` under `[privacy]` is reconciled against the effective values on
load: if any value contradicts the named preset the config is labelled
`custom` (one warning) and the values are kept exactly as written; an
explicit `custom` stays `custom`. Under `[content_blocking]` the named preset
`standard` or `strict` decides the four category flags; flags listed next to
a preset that differ from it are ignored with a warning and rewritten to the
preset's values on the next save, while `custom` honours the individual
flags. If the file cannot be parsed at all, Altrum starts with
the built-in defaults and says so; the file is left as it is until the next
save. A save regenerates the file from the running configuration in a
canonical commented form, so comments you added by hand are not preserved.
The file is written on first run with mode `0600` inside a `0700` directory;
saves use a unique `0600` temporary file in the same directory, fsync and
rename, so an interrupted save leaves the previous complete file.
[docs/ARCHITECTURE.md](ARCHITECTURE.md) has the validation bounds and
the save path.

## Session

`$XDG_DATA_HOME/altrum/session.json` stores the open `http(s)` tabs (URL,
title, pinned state, zoom), the active tab and a format version (`1`).
New-tab pages and non-web URLs are not stored, and credentials embedded in a
URL (`http://user:pass@host/`) are stripped before saving.

- **When it is written:** within about 2 seconds of a tab change (new, close,
  switch, navigate, pin, zoom, …). The first unsaved change starts a 2-second
  timer; whatever the state is when it fires is saved, and the next change
  starts a new timer. The session is also written synchronously on a clean
  close (`[×]`, the window manager's close action, or the app's exit path).
  `restore_session = false` disables both reading and writing.
- **How it is written:** the JSON is serialized in memory and written to a
  fresh, uniquely named `0600` temporary file (`session.json.tmp.<pid>.<16
  hex>`, created exclusively with `O_CREAT | O_EXCL`) in the `0700` data
  directory, fsynced, renamed over `session.json`, and the directory is then
  fsynced. The temporary file is removed on failure. A failed or interrupted
  write therefore leaves either the previous complete `session.json` or the
  new complete one; a half-written session never appears under the real name.
  The new session is size-checked (8 MiB) before anything touches the disk.
- **One writer per profile:** on startup Altrum takes a non-blocking advisory
  lock (`flock`) on `$XDG_DATA_HOME/altrum/session.json.lock`. The lock file is
  created `0600` and never deleted. A second Altrum started on the same
  profile still reads the session and browses normally, but does not write,
  rename or move aside the session file (a notice says tabs in that window
  will not be saved); the first instance's session is untouched by the second
  window's tabs and by its exit. If the lock cannot be opened, that window
  likewise runs read-only with a notice. `flock` is advisory and aimed at
  local filesystems: it protects against another Altrum, not against a
  non-cooperating program or a filesystem where `flock` is a no-op.
- **What it tolerates:** the file is read with the 8 MiB limit first, then
  parsed to a raw JSON value so the `version` is inspected **before** any
  full deserialization. Up to 256 tabs are restored. Each tab record is parsed
  on its own: a malformed, non-web or credential-carrying entry is skipped
  with a note while the rest is restored, and the active-tab index is
  remapped to the tab that was actually active (or clamped if it pointed at a
  dropped record).
- **Newer-version files are never touched:** if `version` is newer than 1
  (compared numerically, so a fractional version like `1.5` also counts),
  Altrum shows a notice, starts with a fresh new-tab window, and disables all
  session writing for that run. The file is not renamed, not backed up and
  not rewritten — it stays byte-for-byte identical, including on close.
- **Unusable files are moved aside, never overwritten or lost:** a truncated,
  malformed, oversized or non-object file is renamed to `session.json.invalid`
  (bytes kept for inspection) and Altrum starts fresh with a notice. If that
  name already exists, the next free name is used (`session.json.invalid.1`,
  `.invalid.2`, …); an earlier backup is never clobbered. If the rename itself
  fails, or another instance owns the profile, the file is left where it is
  and session writing is disabled for that run, with a notice.
- **What is restored:** tab order, pinned state, URLs, titles, zoom and the
  active tab. Background tabs are recreated lazily and load when first
  activated, so a dead URL cannot hang startup; the active tab loads at once.
  Scroll position, form contents and back/forward history are not restored.
- **Crash recovery:** because saves happen within ~2 s of tab changes, a crash
  or `kill -9` loses at most about the last 2 seconds of tab changes. It is
  not a full crash-recovery snapshot of page state.

## Data and storage

Everything Altrum persists for the profile lives under
`$XDG_DATA_HOME/altrum/` (usually `~/.local/share/altrum/`), with the
directory created `0700`. The configuration file is separate, at
`$XDG_CONFIG_HOME/altrum/config.toml` (`0600` in a `0700` directory).

| Path | Contents | Mode |
| --- | --- | --- |
| `altrum.db` | history, bookmarks, download history (with its owning instance), permission decisions and the running-instance registry (SQLite, schema version 2) | `0600` |
| `bookmarks.html` | last bookmark export in Netscape bookmark format, written only when you export | `0600` |
| `session.json` | open tabs (see [Session](#session)); with `session.json.lock` and `session.json.invalid*` | `0600` |
| `altrum.db.invalid*` | a database that could not be opened, kept for inspection | as it was |
| `diagnostics/` | local diagnostic reports you generated (`diagnostic-<unix-seconds>.json`, at most 50), never transmitted | `0700` dir, files `0600` |
| `exports/` | readable data exports you requested (`history-*.json`, `bookmarks-*.html`, `settings-*.toml`, `permissions-*.json`, `diagnostics-*.json`) | `0700` dir, files `0600` |
| `webkit/chrome`, `webkit/sites` | cookies, cache, local storage and HSTS state per context, managed by WebKitGTK | `0700` |
| `webkit/blocking` | compiled content-blocker rules (generated from the bundled local rules), managed by WebKitGTK | `0700` |

What you *download* is written wherever you choose or configure, not here.

- **Schema (version 2).** `PRAGMA user_version` is the authoritative schema
  version (currently `2`). The tables are `meta`, `history`, `bookmarks`,
  `downloads` (now with an `owner` column naming the instance that started
  the download; `''` means an orphan from an older schema), `instances` (one
  row per running normal window: `id`, `pid`, `proc_start`, `started_at`,
  `heartbeat_at`) and `permissions` (`origin`, `kind`, `decision`,
  `updated_at`); their full columns are listed in
  [docs/ARCHITECTURE.md](ARCHITECTURE.md). A database from an older
  version (version 1, or an empty version-0 file) is migrated inside one
  transaction by running the steps in order (0→1→2), so a crash
  mid-migration leaves the previous version intact; the e2e suite upgrades a
  real schema-v1 database holding history, a bookmark, a finished download
  and an in-flight row, and checks that every row survives. A file with
  version 0 that already contains tables (a foreign SQLite database that
  happens to be at `altrum.db`) is not touched: persistence is disabled for
  that run with a notice.
- **Journal mode: rollback journal, not WAL.** The database runs with
  `journal_mode = DELETE` and `synchronous = FULL` (plus
  `secure_delete = ON`, `temp_store = MEMORY`). Every write is a single
  committed transaction (fsynced before it is reported as saved), and no
  `-wal`/`-shm` files are kept. WAL was tried first and abandoned after a
  live test showed silent data loss: GTK's native file chooser opens every
  file it lists, and listing the data directory (the starting folder of
  bookmark import) makes the process close descriptors for `altrum.db*`.
  POSIX advisory locks are dropped when a process closes any descriptor for
  those files, so another SQLite connection closing at that moment could
  checkpoint and delete the WAL file while Altrum kept writing into the
  unlinked file — writes that reported success but never appeared in
  `altrum.db`. In rollback-journal mode locks are held only for the duration
  of a short transaction on the main thread, with no long-lived sidecar to
  lose. The regression test
  `store::tests::database_locks_survive_folder_listing_and_another_connection_closing`
  repeats that sequence and asserts the journal mode and that later writes
  are visible to an independent connection.
- **Concurrent instances.** Several Altrum windows may use one profile at
  the same time; both record history, bookmarks and downloads into the same
  database (the e2e suite checks two instances writing and `PRAGMA
  integrity_check` returning `ok`). The connection waits up to 3 s
  (`busy_timeout`) for another instance's transaction. Each window reads
  current rows from the database when it builds a page snapshot, so a visit
  recorded in one window appears in the other's history page on its next
  render. The session file remains single-writer (see
  [Session](#session)).
- **Instances, download ownership and orphan recovery.** Each normal window
  registers itself in `instances` at startup (id `<pid>-<start-nanos>`) and
  removes its row on a clean exit (window closed via `[×]`, the window
  manager or the palette, or the app's exit path); a session-read-only
  second instance on the same profile is registered too. A download row
  records the id of the instance that started it. At startup a window first
  sweeps the registry: a row is dead when its pid no longer exists, when the
  process start token (`/proc/<pid>/stat` field 22) differs from the recorded
  one (pid reuse), or — when no start token is available — when its
  heartbeat is older than 120 s; rows older than 7 days are dropped
  regardless. Then any `downloading` row whose owner is not alive (including
  the empty owner of a pre-version-2 row) is marked `interrupted`. A second
  instance starting while another instance is alive and downloading
  therefore never touches that instance's active rows, and two instances
  downloading the same URL produce two rows owned separately. A row still
  owned by a live instance is never removed by the 500-row download-history
  prune. Instances without `/proc` (non-Linux) are judged by heartbeat
  freshness alone.
- **Bounds.** The history, bookmarks and downloads pages render at most 300
  rows; a page's search still runs against the whole table. History search
  answers at most 500 rows; the download table keeps the newest 500 rows
  (pruned at launch); bookmarks are capped at 5000; a bookmark import reads
  at most 4 MiB and inspects at most 10,000 entries. All text read from the
  store is inserted into the chrome as text nodes, never as HTML.
- **Corrupt databases are moved aside, never destroyed.** On open the
  database is checked (`user_version`, `PRAGMA quick_check`, and the expected
  tables) before use. A file that is not a SQLite database, is corrupt, or
  lacks the expected schema is renamed to `altrum.db.invalid` — with any
  legacy `-wal`/`-shm` sidecars renamed to `altrum.db-wal.invalid` etc., and
  with `.invalid.1`, `.invalid.2`, … if that name already exists. A fresh
  database is created and a notice names the backup. If the old file cannot
  be moved aside, no new database is created over it; persistence is disabled
  for that run instead.
- **Newer databases are left byte-for-byte untouched.** A `altrum.db` whose
  `user_version` is greater than this Altrum understands (for example
  schema 99, written by a future version) is not renamed, not modified and
  gets no sidecars. The browser keeps working with persistence disabled for
  that session and shows a notice saying so. There is no automatic backup of
  a working database and no way to recover deleted rows.
- **Other failures.** If `altrum.db` is not a regular file, the data
  directory cannot be created, the file cannot be read, or the journal or
  schema cannot be prepared, Altrum keeps working without persistence for
  that run and says why on the new-tab, settings and about pages; the
  database file is left where it is.
- **Separate from WebKit's data.** Cookies, cache, local storage, HSTS and
  the compiled content-blocker store live under `webkit/`, managed by
  WebKitGTK and never read or written by Altrum's store; the SQLite database,
  session file, diagnostic reports and exports are managed by Altrum and
  never opened by WebKit. Deleting `webkit/` resets normal-window site data
  (the compiled filter is rebuilt from the bundled rules on the next launch)
  without touching history, bookmarks, downloads or permission decisions;
  deleting `altrum.db` resets history, bookmarks, download history and
  permission decisions without logging you out of sites.

## Memory, processes and crashes

- **Per-tab processes.** Every site tab is its own WebView with its own
  WebKitWebProcess, in the separate `sites` data context and without an IPC
  handler (see "Trust and privacy model"). The chrome runs in the `chrome`
  WebKitWebProcess, and two WebKitNetworkProcesses exist (one per data
  context). A [private window](#private-windows) is a separate Altrum process
  with its own chrome, site and network processes, all of which exit when its
  window closes. A fresh new-tab window measured 510–545 MB total RSS on the test
  VM (main process ≈ 180 MB, chrome web process ≈ 225–230 MB, network
  processes ≈ 66 MB each); each loaded site page adds roughly 188–190 MB for
  its web process. RSS counts shared library pages in every process, so the
  sum overstates unique physical memory.
- **Background tabs** stay loaded: they use no measurable CPU (0 CPU ticks
  over the sampled intervals) but keep their memory. Altrum does not suspend,
  discard or auto-unload background tabs, so switching is instant and page
  state (forms, scroll position) is never lost behind your back; closing a
  tab is the way to release its memory.
- **Closing a tab destroys its WebView** and the tab's web process exits.
  Closing loaded site tabs one at a time, total RSS fell 1091 MB → 902 → 714
  → 528 MB as each web process exited. A crashed or closed page never affects
  the chrome process, the network processes or other tabs' processes.
- **Page-process crashes.** If a site tab's web process dies (crash, memory
  limit, killed externally), Altrum keeps the tab and its URL/title, clears
  the loading indicator, and shows `page process <reason> — press Ctrl+R to
  reload this tab` (reason: `crashed`, `ran out of memory`, `was terminated`,
  or `ended unexpectedly`). Pending find answers for that tab are discarded:
  an open find strip on that tab returns to `searching…` and re-runs the query
  once the reloaded document finishes loading. **Altrum does not reload
  automatically**; `Ctrl+R` starts a fresh web process and reloads the tab. A
  dead WebKitNetworkProcess is not handled beyond the affected loads showing
  the normal load-failed notice.
- **Scaling** is linear in the number of loaded site tabs (about one web
  process and ~190 MB per loaded site page); the chrome and network processes
  stay constant.

## Trust and privacy model

- **One privileged context.** The chrome (new-tab page, history, bookmarks,
  downloads, settings, about, overlays, toolbar) is a single WebView served
  from the embedded `browser://newtab/` origin, running in its own WebKit data
  context (`$XDG_DATA_HOME/altrum/webkit/chrome`, mode `0700`). Every internal
  page is a view of that one document — `browser://history/` and the others
  are never fetched over the network, and only the exact `browser://<page>`
  and `browser://<page>/` forms are accepted from the address bar or session
  restore. It is the only WebView with an IPC handler, and the only one whose
  WebKit context has the `browser://` custom protocol registered. Its IPC takes
  a closed enum of JSON commands with unknown fields rejected and bounded
  string lengths; it never accepts raw URLs to execute, JavaScript,
  filesystem paths or shell commands. Navigation, tab, find, overlay and
  window-layout commands are joined by the Phase 2 commands
  (`open_internal`, `internal_search`, `delete_history`, `clear_history`,
  `bookmark_current`, `edit_bookmark`, `save_bookmark`, `delete_bookmark`,
  `import_bookmarks`, `export_bookmarks`, `cancel_download`, `open_download`,
  `reveal_download`, `clear_finished_downloads`, `set_shortcut`,
  `reset_keybindings`, `omnibox_query`, `update_settings`, `reset_settings`,
  `palette_run`) and the Phase 3 commands `permission_decision`,
  `revoke_permission`, `clear_permissions`, `clear_data`, `delete_site_data`,
  `refresh_site_data`, `export_data`, `generate_diagnostic`,
  `delete_diagnostic`, `clear_network_log` and `disable_all_consent`.
- **Values are re-validated natively.** The chrome is a presentation layer
  with no authority: history queries, bookmark fields, settings patches,
  keybinding chords, palette ids and download ids sent over IPC are validated
  again in native code against the same rules used by the menus and
  shortcuts. `palette_run` carries only an id from the fixed native list of
  palette entries (plus "run this built-in theme"); the command palette UI
  does not define commands. An `open_download`/`reveal_download` command
  only acts on a row recorded as completed in the database, and
  `import_bookmarks` opens a native file chooser — the chrome never supplies
  a path. `permission_decision` carries only the snapshot's prompt id and a
  closed decision value (an unknown, stale or already-answered id does
  nothing); export and clear categories are closed enums; `delete_diagnostic`
  accepts only plain `diagnostic-*.json` names (no path parts);
  `delete_site_data` accepts only a host string; `revoke_permission` only an
  origin and kind that are actually stored.
- **Browser data never enters a site page.** History, bookmarks, download
  rows and settings are rendered only in the chrome document, as text nodes.
  Site WebViews get no IPC, no `browser://` protocol and no data-store
  access; a page cannot read, add, delete or search history or bookmarks.
  Download filenames are sanitised natively before they reach a path.
- **Untrusted pages are separate WebViews in a separate WebKit context.** Every
  site tab gets its own WebView, created in a second WebKit data context
  (`$XDG_DATA_HOME/altrum/webkit/sites`, mode `0700`) that has **no custom
  protocol registered**, no IPC handler, a permission handler that only
  reports the request (origin and kind) to native code and waits for your
  prompt or stored decision, and a navigation policy that only allows
  `http:`, `https:`, `about:blank` and `about:srcdoc`. Altrum injects no
  scripts into site pages with one opt-in exception: when you enable the GPC
  or DNT signal, a small fixed script that only sets
  `navigator.globalPrivacyControl` / `navigator.doNotTrack` (and
  `window.doNotTrack`) is injected at document start — the only UserScript
  Altrum installs. Cookies, cache, local storage and HSTS state for normal
  sites persist under `webkit/sites`; clearing that directory resets site
  data. Content-blocking rules are attached to each site WebView when it is
  created (and removed for hosts in the exception list); a private window
  compiles the same local rules in its own process. A private window's site
  WebViews use an ephemeral session: nothing they store survives the window.
- **Scheme and navigation edge cases (measured on WebKitGTK 2.54.5).** A page
  navigating to `browser:`, `data:` or `mailto:` (top-level or in a frame) is
  blocked by the navigation policy with a visible notice. `file:` link
  navigation and `javascript:` links produce no navigation decision in
  WebKitGTK before Altrum's policy runs: `file:` is silently refused by the
  engine (nothing loads, no notice is shown) and `javascript:` links run in
  the page's own context, which has no IPC and no access to the chrome. Those
  two outcomes are engine guarantees, not Altrum checks. `window.open()` of
  any disallowed scheme is caught by Altrum's pop-up handling and reported;
  see the pop-up rules below.
- **Frames.** Because the policy runs for every frame navigation, a page
  cannot embed `browser://` or load `data:`/`mailto:`/`file:` subframes; a
  blocked subframe shows a notice and stays empty. `about:srcdoc` frames are
  allowed so `srcdoc` iframes keep working. Links that target a named frame
  stay inside that frame. One consequence of a single flat policy: a page
  that deliberately uses `data:` iframes for non-web content will have them
  blocked.
- **Pop-ups.** `target=_blank` links and `window.open()` never create native
  windows. For an allowed URL Altrum opens a new foreground tab (a fresh
  WebView with no opener handle) and denies the engine pop-up. Requests are
  rate-limited per source tab: at most 3 per rolling second, with the rest
  blocked and reported in a notice; the overall 256-tab limit applies too.
  Pages that need the returned window handle will not work as designed.
- **Permissions.** A WebKit permission request is never granted silently. In
  a normal window Altrum's permission handler reports the requesting origin
  and kind to native code and holds the request until you answer the prompt
  (focus starts on `[deny]`) or a stored "always" decision applies; with no
  answer (tab or window closed) it is denied, and a page without a web origin
  is denied immediately. In a private window decisions last only for the
  window. The section [Website permissions](#website-permissions) has the
  details; a probe page that is never answered sees audio capture rejected
  (`NotAllowedError`) and `Notification.requestPermission()` resolve to
  `"denied"`.
- **TLS.** Certificate validation is WebKitGTK's. Altrum installs a TLS-error
  hook that only reports the failure and returns `false`, so an invalid
  certificate is never accepted, and Altrum has no override flag or UI. The
  status label distinguishes `https?` (unvalidated), `tls` (validated after
  load) and `tls!` (TLS error; see the table above). A self-signed test host
  produced `tls!`, a `cert error for \`host\`: untrusted certificate
  authority — refused, not bypassed` notice and WebKit's "Unacceptable TLS
  certificate" page; the real page never loaded.
  `openssl`/system certificate store settings still apply to WebKitGTK as they
  do to any GTK web view.
- **No telemetry.** Altrum has no analytics, no remote suggestion endpoint and
  makes no network requests of its own: omnibox suggestions, history, bookmark
  search, import/export, the settings page and the command palette are all
  local (the only "search" requests are the page load when you actually open
  a search result). No accounts, no sync, no cloud. The pages you open do, of
  course, make their own requests, and WebKitGTK may consult its normal site
  data under the directories above.
- **What Altrum does and does not guarantee.** Altrum guarantees the
  separation described here: site WebViews cannot call the chrome IPC, cannot
  load `browser://`, cannot open native windows, and never receive a
  permission grant without an explicit answer (or a stored "always" decision
  or a private-window answer). Altrum's content blocking, cookie policy,
  GPC/DNT signals and site-data controls are implemented in Altrum's own code
  using WebKitGTK's settings, and are documented together with their limits;
  they are not a claim to defeat tracking or fingerprinting. The engine
  itself (WebKitGTK's web-process sandbox, TLS implementation and JIT
  hardening) is the distro's WebKitGTK; Altrum does not add its own sandbox
  or certificate pinning. "No telemetry" refers to Altrum's own code and its
  consent-gated categories — none of which has an endpoint — not to the sites
  you visit.

## Repository preparation and git workflow

The workspace was prepared for a **private** GitHub repository, but no Git
repository, remote or GitHub project has been created and nothing has been
committed, pushed or published: that step needs the owner's explicit
authorisation and credentials this workspace does not have.

- **What is in the tree.** `src/`, `tests/e2e/` (harness and local fixture
  server), `docs/` (`ARCHITECTURE.md`, `ARTWORK-REFERENCES.md` and the Phase 4
  records `SECURITY-AUDIT.md`, `PRIVACY.md`, `TRACKING-PROTECTION.md`,
  `PERFORMANCE.md`, `DEPENDENCIES.md`, `COMPATIBILITY.md`,
  `ALPHA-READINESS.md`, `LIMITATIONS.md`, `VERIFICATION-HISTORY.md`), `artifacts/`
  (curated verification screenshots and contact sheets), `run.sh`,
  `Cargo.toml`/`Cargo.lock`, `rust-toolchain.toml`,
  `.github/workflows/ci.yml`, `README.md` and `.gitignore`.
- **What `.gitignore` keeps out.** Build output (`target/`), anything under
  `uploads/` and `recordings/` (user files), local screenshot scratch output,
  test or runtime profiles, SQLite databases and their journals (`*.db*`,
  `*.sqlite*`), session files, diagnostics and exports, environment files,
  keys and credentials, and editor/IDE or agent-local configuration. Curated
  files in `artifacts/` are deliberately not ignored.
- **Sensitive-information review.** README, docs and artifacts were reviewed
  before hand-off. The screenshots show only fixture pages on `127.0.0.1` and
  temporary profile paths under `/tmp`; the documents contain no credentials,
  tokens, e-mail addresses or personal file paths. One e2e fixture URL embeds
  the literal `alice:secret` userinfo to prove that credentials are stripped
  before history is written; it is a test value, not a secret.
- **Licence finding.** `Cargo.toml` declares `license = "MIT"` and
  `publish = false`, but the tree has **no `LICENSE` file**. This is flagged
  for the owner and was intentionally left unchanged — adding a licence file
  or changing the declared terms needs the owner's approval. No third-party
  code or assets are bundled; [docs/ARTWORK-REFERENCES.md](ARTWORK-REFERENCES.md)
  lists the references that influenced the artwork and their licences.
- **Suggested workflow once the private repository exists:**
  - keep `main` always green and protected — require the `check` and `e2e`
    jobs before merging;
  - work on short-lived branches (`feat/…`, `fix/…`, `docs/…`), open a pull
    request per change and squash-merge it after CI passes;
  - make one initial commit of the current tree on `main` once the licence
    question is settled, tag it (for example `v0.1.0` or `phase3.1`) and keep
    the version in `Cargo.toml` as the single source for the reported version;
  - tag releases as annotated semantic versions (`v0.1.0`, `v0.2.0`, …) with
    a short changelog, after running the full local check list under
    [Building and running](#building-and-running) (the hosted workflow has
    not been exercised yet);
  - never commit `uploads/`, profiles, databases or anything matched by
    `.gitignore`, and keep `artifacts/` limited to curated, reviewed images.

## Limitations

Altrum is early software and has real limits; the full list, with the numbers
behind each item, is in [docs/LIMITATIONS.md](LIMITATIONS.md). In short:

- **Linux (GTK 3 + WebKitGTK 4.1) only**, and **not Chromium**: sites that
  require Chrome-only APIs or DRM video will not work, and codec support
  depends on the distro's GStreamer plugins.
- **No extension, sync, account, password-manager, reader-mode, Vim-mode or
  link-hint features**, and no VPN/Tor or anonymity claims; nothing is
  stubbed in their place.
- **Content blocking is a small bundled host/path list** (100 rules in
  standard, 118 in strict), not a full EasyList/EasyPrivacy engine — see
  [docs/TRACKING-PROTECTION.md](TRACKING-PROTECTION.md).
- **Website permission prompts are conservative**: WebKitGTK does not tell
  Altrum which origin asked for a sensitive permission, so requests from pages
  that embed frames are denied outright, pending requests are capped and time
  out, and some request kinds are always denied — see
  [docs/SECURITY-AUDIT.md](SECURITY-AUDIT.md).
- **Memory and artwork cost** are dominated by WebKitGTK and by software
  rendering: roughly 550 MB RSS for one window here plus ~200 MB per site
  tab, and artwork still costs CPU on the new-tab page — figures in
  [docs/PERFORMANCE.md](PERFORMANCE.md).
- **Not production-ready**: the readiness assessment, including what was and
  was not verified, is in
  [docs/ALPHA-READINESS.md](ALPHA-READINESS.md).


## Verified in the development environment

Phase 4 was verified on 2026-12-25 in the development VM described in
[docs/PERFORMANCE.md](PERFORMANCE.md#2-environment-and-method) (4 CPU
cores, no GPU acceleration, X11 on a nested Xephyr display, rustc 1.100.1,
node v24.22.3, python 3.13.5).

- **Automated:** `cargo fmt --all -- --check` clean; `cargo clippy
  --all-targets --all-features -- -D warnings` clean (after moving two
  test-only constant assertions into `const { … }` blocks); `cargo test
  --locked` **183 passed, 0 failed**; debug and release builds succeed
  (release binary sha256 `71ab9ae3…`); `node --check src/ui/assets/app.js`,
  `sh -n run.sh`, `bash -n tests/e2e/run.sh`, `bash -n tests/compat/smoke.sh`
  and `python3 -m py_compile tests/e2e/server.py` are OK.
- **End-to-end:** `tests/e2e/run.sh` on the release binary against local
  fixtures — **362 passed, 0 failed**, including 44 new Phase 4 checks. A
  first run had 6 failures, all in new Phase 4 checks; they were traced to a
  fixture gap and two wrong expectations (the details are in
  [docs/ARCHITECTURE.md](ARCHITECTURE.md#172-end-to-end-suite-testse2erunsh-local-fixtures-release-binary)),
  fixed without weakening any assertion, and the suite was rerun. The
  release binary rebuilt after the last (test-only) source edit is
  byte-identical to the one the suite ran on.
- **Artwork performance:** the default `balanced` preset measured a median
  **−30.2 %** (mean −29.2 %) artwork CPU across the 25 animated modes
  against the previous renderer on the same machine, and `low_power` a
  median −55.7 %; `torus` barely moved in `balanced` (−2.9 %). Method,
  per-mode table and caveats: [docs/PERFORMANCE.md](PERFORMANCE.md).
- **Public sites:** a manual smoke check of ten public sites plus one
  unresolvable host on the release binary — all ten rendered and the error
  page appeared as expected; an earlier attempt hit one transient failure on
  www.gnu.org during a host-side TLS stall, and two retries loaded it
  normally. See [docs/COMPATIBILITY.md](COMPATIBILITY.md).
- **Dependencies:** a manual RustSec advisory match found no match for any
  locked dependency; `cargo-audit` was not run (not installed) — see
  [docs/DEPENDENCIES.md](DEPENDENCIES.md).
- **Screenshots:** the Phase 4 captures are the `phase4-*.png` files in
  `artifacts/` (settings, artwork performance controls, consent centre,
  outbound log, permissions, content blocking, the new-tab page at the three
  presets, and the public sites).
- **Not verified / not run:** GitHub-hosted CI has never run;
  `cargo-audit`/`cargo-deny` were not installed; Wayland, HiDPI,
  multi-monitor, audio/video, printing, screen readers, clipboard prompts,
  crash dumps, real disk-full conditions and multi-hour memory growth were
  not exercised; tracker blocking was not tested against live third-party
  scripts. The full lists are in [docs/LIMITATIONS.md](LIMITATIONS.md),
  [docs/COMPATIBILITY.md](COMPATIBILITY.md) and
  [docs/ALPHA-READINESS.md](ALPHA-READINESS.md).
- **Repository:** no Git repository exists, nothing was committed, pushed or
  published, there is no `LICENSE` file (owner decision), and the updated CI
  workflow has not run on a hosted runner.