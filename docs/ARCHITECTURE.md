# Altrum Browser architecture

The verification sections preserve the names of the Bowser builds tested.
For current paths see [Upgrading from Bowser](INSTALL.md#upgrading-from-bowser).
The process chooses one profile name at startup for configuration, database,
session, locks and WebKit storage. No files are copied or merged.

This document records the decisions made **before** Phase 1 implementation, followed by what was actually built and verified. Sections 1–7 are the design record; section 8 lists implementation details and deviations, and section 9 records how Phase 1 (including the hardening pass and the Phase 1.2 stabilization/performance pass) was verified. Section 10 describes the Phase 2 implementation — "Persistence, Internal Pages and Browser Productivity": the SQLite store, history, bookmarks, downloads, internal pages, command palette, settings, omnibox and configurable keybindings — section 11 records how Phase 2 was verified; section 12 describes the Phase 3 implementation — "Privacy, User Autonomy, Personalization and Reliability": consent and diagnostics, the outbound-request log, private windows, website permissions, cookie and site-data controls, content blocking, privacy signals, the expanded artwork system, exports, download ownership and recovery, and schema version 2 — and section 13 records how Phase 3 was verified and what remains unverified. It is a working engineering document, not a product pitch.

## 1. Requirements that drive the choice

| Requirement | Consequence |
|---|---|
| Real websites: HTML, CSS, JavaScript, media, modern standards | Use a maintained engine. Do not write a renderer. |
| Linux first; keep Windows/macOS reachable | Prefer a cross-platform shell plus a platform webview, or a portable embedding layer. |
| Distinct terminal chrome with overlays, find bar, ASCII art | The browser UI needs arbitrary 2D layout and fast iteration. |
| External pages must never reach native commands | Browser chrome and web content must be separate browsing contexts. |
| Small download, low memory, no Chromium-sized build | Avoid bundling Blink unless no alternative passes the requirements. |
| Secure update story | Depend on a system-updated engine where possible. |

## 2. Options evaluated

| Option | Standards / media | Linux packaging | Memory and footprint | Devtools | Privileged-UI separation | Verdict |
|---|---|---|---|---|---|---|
| **Wry 0.58 + Tao 0.38 + WebKitGTK 4.1** | Very good. WebKitGTK 2.54 is current and supports modern HTML/CSS/JS and media (codec support depends on the distro's GStreamer plugins). | Small binary; WebKitGTK is a normal distro package. Requires GTK 3 dev headers at build time. | Lighter than a bundled Chromium. Engine processes are shared by the system. | WebKit Inspector via Wry. | Excellent: one privileged chrome WebView with IPC, every site in its own WebView **without** an IPC handler. | **Selected for Phase 1.** |
| CEF / Chromium Embedded Framework | Best compatibility, including DRM and codec coverage. | 150 MB+ distribution per platform; must ship and patch Chromium yourself. | Highest memory use; multi-process. | Chromium DevTools. | Good, but more native plumbing. | Too heavy for the Phase 1 goal and a poor fit for a small terminal utility. |
| Qt WebEngine | Chromium-grade standards and media. | Large Qt + Chromium bundle; licensing and packaging are heavier. | High. | Chromium DevTools. | Good. | Rejected for the same reasons as CEF, with less Linux-desktop-native integration. |
| Servo / Ladybird embeddings | Promising, written in Rust. | Not production-ready for general browsing. | Lower today, but immature. | Limited. | Would need to be built. | Cannot responsibly claim modern-site compatibility. |
| Native GTK widgets for the chrome | n/a | Very native. | Lowest. | n/a | Good. | Rich terminal UI, fuzzy omnibox, and ASCII art are much slower to build and less portable than HTML/CSS/JS. Kept as a fallback for the shell only. |
| Electron / Tauri-style single WebView | Depends on engine. | Easy. | Moderate to high. | Good. | A single WebView containing remote content compromises the boundary. | Rejected as the browser architecture. |

### Why Wry/Tao/WebKitGTK

- **Real engine, not a simulation.** Wry 0.58 exposes navigation, back/forward, zoom, printing, page-load and title events, and the native WebKitGTK view.
- **Separate contexts by construction.** The chrome WebView is the only WebView built with an IPC handler and the only one whose WebKit data context registers the `browser:` custom protocol. Site WebViews cannot call `window.ipc.postMessage` into native code. This is the central trust boundary.
- **Cross-platform shape.** Tao and Wry support Windows (WebView2) and macOS (WKWebView). Linux-specific GTK calls are isolated behind `#[cfg(target_os = "linux")]`; the state machine, navigation resolution, config, find bookkeeping and UI are platform-neutral.
- **Linux-first details are testable.** WebKitGTK is the same engine family used by GNOME Web/Epiphany and numerous desktop apps, so security fixes arrive through distro updates.

### Accepted trade-offs and risks

1. **Not Blink.** A small number of sites test for Chrome/Blink or depend on Chromium-only APIs. Wry uses the engine's default user agent, so sites that sniff "Chrome" or require Widevine DRM, Chromium extensions, or Web Bluetooth may behave differently. This is a real limitation, not something hidden by a spoofed user agent.
2. **Codec coverage is environmental.** H.264/AAC playback depends on the installed GStreamer plugins. WebM/VP9 and open codecs generally work.
3. **WebKitGTK is Linux-only.** Windows and macOS need their own engine-specific handlers (for example WebView2 navigation events) in a later milestone. Phase 1 compiles for Linux; other platforms are an explicit porting target, not a tested deliverable.
4. **GTK 3 is required by Tao/Wry on Linux.** GTK 3 is maintained but old; this is an upstream constraint, not a reason to switch engines today.
5. **Native window controls need custom handling.** An undecorated GTK window does not get titlebar dragging, edge resizing, or system window controls for free. Phase 1 wires those to the native window with an environment-variable escape hatch, `ALTRUM_NATIVE_DECORATIONS=1`.
6. **Pop-up policy is binary in Wry.** "Open in new tab" links are routed to a new Altrum tab and the engine popup is denied (`NewWindowResponse::Deny`). A pop-up that expects a script handle to the opened window will not get one. This keeps window management inside Altrum and is documented in the README.
7. **Site isolation** is provided by WebKit's process model and by using a distinct WebView per tab in a WebKit data context that has no privileged protocols. The UI never injects page scripts into sites, and sites never receive the privileged IPC object.
8. **The engine's own guarantees are not Altrum's.** TLS validation, the web-process sandbox, cookie handling and JIT hardening come from the distro's WebKitGTK. Altrum adds the boundary in this document, not a second sandbox.

## 3. Component boundaries

```
src/
├── main.rs        process entry; calls app::run()
├── app/           event loop, App state, native window, event/command dispatch (events.rs, keys.rs: shortcut registry)
├── browser/       chrome and content WebView factories, navigation policy, TLS hooks, find bridge, download bridge
├── engine/        Wry/Tao pinning notes and thin engine capability helpers
├── find/          find-session state machine: query/sequence correlation, pending, rerun
├── tabs/          tab records, lifecycle, pin/reorder/duplicate/restore rules
├── navigation/    address-bar input -> URL or search URL; URL display; security labels
├── commands/      closed set of UI commands and validated IPC decoding
├── ui/            embedded protocol assets, state snapshots, chrome presentation (assets/: index.html, app.css, app.js)
├── config/        TOML config in $XDG_CONFIG_HOME/altrum/config.toml (default.toml, validation, patches, canonical TOML)
├── storage/       XDG paths, session.json load/save, atomic private writes, move-aside backups
├── store/         SQLite store: schema/migrations, history, bookmarks, downloads persistence
├── history/       pure history helpers: Scope, query terms, LIKE patterns, time
├── bookmarks/     bookmark normalisation, Netscape HTML import/export
├── downloads/     download states, filename sanitisation, collision naming, origin labels
├── internal/      InternalPage enum, exact browser:// URL parsing, titles
├── privacy/       URL/scheme policy for site WebViews, trusted UI origin, persistable URLs
└── lib.rs         module wiring for the binary and the integration/unit tests
```

Phase 2 filled in the directories that Phase 1 left reserved (`store/`, `history/`, `bookmarks/`, `downloads/`, `internal/`); no later-milestone directory is stubbed with fake behavior.

### UI and native state

- `ui/` is a static HTML/CSS/JS application embedded in the binary with `include_str!` and served from the custom `browser://newtab/` protocol.
- Native code owns tabs, URLs, titles, loading state, zoom, navigation state, security labels, find bookkeeping, config and window state. The UI renders **snapshots** pushed by native code and sends **commands** back. It is not an independent source of truth.
- The chrome WebView fills the window when the active tab is the new tab, or when an `omnibox`, `menu` or `help` overlay is open (those overlays are opaque full-window panels re-stacked above content WebViews, which are never made transparent).
- On a site tab with no overlay, the chrome occupies only the header strip and the active site WebView fills the rectangle beneath it.
- `find` is the exception: it is a **strip**, not a full panel. The chrome holds the header plus the find strip below it, and the site WebView fills the remaining space so matches stay visible while searching. The strip's height is measured in the chrome UI and sent as `find_height` (clamped to 40–600 px, default 128).

### Trust boundary

| Surface | IPC handler | Custom protocol | Navigation |
|---|---|---|---|
| Browser chrome (`browser://newtab/`), in the `chrome` WebKit context | Yes: JSON commands only | Serves the embedded chrome assets | Navigation away from the trusted origin is blocked |
| Site WebViews, all in the separate `sites` WebKit context | **No** | None registered: `browser:` does not exist in this context | Main frame and subframes: only `http:`, `https:` (with a host), `about:blank` and `about:srcdoc` are allowed; other schemes seen by the policy (`browser:`, `data:`, `mailto:`, …) are blocked with a visible notice; `file:` is refused silently by WebKitGTK before the policy runs; `javascript:` links execute in the page's own context (no IPC, no chrome access) |
| New-tab artwork | Runs inside the chrome origin | Same | No network access |

New windows: `target=_blank` and `window.open()` never create native windows. For an allowed URL Altrum emits `OpenInNewTab` and returns `NewWindowResponse::Deny`; disallowed schemes produce a blocked-window notice. A per-source-tab budget allows at most 3 pop-ups per rolling second; further requests are denied with an "opening tabs too quickly" notice, and the global 256-tab limit still applies. The opened tab is a fresh WebView with no opener handle, so pages that need the returned window reference will not work.

Permission requests are never granted silently. Since Phase 3 a request from an `http(s)` origin is registered by the native handler, reported to native code and held until the user answers the prompt or a stored "always" decision applies; a view with no web origin is denied immediately, and a prompt left unanswered by a closed tab or window is denied (camera, microphone, geolocation, notifications and all other kinds; §12.4). The site WebViews still have no IPC handler and no custom protocol — the decision is native state.

IPC is an allow-listed command enum. Native code never accepts a raw URL to execute, arbitrary JavaScript, filesystem paths, shell commands, or window/navigation arguments from site content. State is pushed to the UI as JSON; JSON is passed to `JSON.parse`, never evaluated as code.

Remote search suggestions and telemetry have no transport in Phase 1, and Phase 3 keeps that position: remote suggestions are a separate consent category that is off by default and has nothing to connect to, like every other optional category (§12.1). Suggested queries are generated locally.

## 4. Data and persistence

- `$XDG_CONFIG_HOME/altrum/config.toml` (fallback `~/.config/altrum/config.toml`) is created on first run and is the supported user-editing surface for appearance, artwork, and search engines. The directory is `0700` and the file `0600`; creation goes through the same atomic private-write helper as the session.
- `$XDG_DATA_HOME/altrum/session.json` (fallback `~/.local/share/altrum/session.json`, directory `0700`, file `0600`) stores the Phase 1 session: a JSON object `{"version":1,"active":<index>,"tabs":[{"url","title","pinned","zoom"}, …]}`. Only validated `http(s)` URLs with a host are written (`privacy::session_url` strips credentials and other user-info); new-tab pages are never stored. Entries are validated again on load.
- **Limits and versioning.** `MAX_SESSION_TABS = 256` (equal to the live `MAX_TABS`), `MAX_SESSION_BYTES = 8 MiB`, `SESSION_VERSION = 1`. Reading checks the size first (regular file, metadata length, then the string length), parses to a generic `serde_json::Value` and requires a top-level object — `#[serde(default)]` would otherwise let a JSON array deserialize as a session.
- **Version before everything.** `version` is inspected on the raw JSON value before any tab is interpreted. A numeric version above `SESSION_VERSION` (fractional values are compared as floats, so `1.5` is newer) returns `Failed { incompatible: true }`: the app sets `session_writable = false` and never writes, renames or backs up `session.json` in that run, so the file stays byte-for-byte intact even on close. A missing `version` means 1; a non-numeric, zero or negative version is `Failed { incompatible: false }`.
- **Tolerant records and active remap.** `tabs` must be a list; each element is parsed on its own so one malformed record, a non-web URL or a credential-carrying URL is skipped with a note while its neighbours survive. Original indices are kept while records are filtered, so the saved active index is remapped to the kept record that was active, or falls back to the first tab when it pointed at a dropped or invalid entry. Notes report truncation over 256 tabs, skipped URLs, stripped credentials and a remapped active index. Loaded sessions respect the same limits as writes.
- **Load outcomes (`SessionLoad`).** Missing → fresh start. `Loaded { session, notes }` → the sanitized session (an empty tab list still ends in a new tab). `Failed { incompatible: false }` (malformed, truncated, oversized, not a regular file or not an object) → `move_aside` puts the file at `session.json.invalid`, or the first free `session.json.invalid.N`; the backup is claimed with a hard link that fails atomically when the destination exists (rename fallback only if the destination is still absent) and the original is removed only after the backup exists, so an earlier backup is never overwritten. Altrum then starts fresh with a notice. If the move fails, or another instance holds the profile lock, the original is left untouched, `session_writable = false` and the notice says the file will not be overwritten.
- **Writes.** `save()` clones and sanitizes the session, serializes it, refuses output over 8 MiB (`to_json`), and calls `write_atomic`: a fresh `session.json.tmp.<pid>.<16 hex>` is created with `O_CREAT | O_EXCL` and mode `0600` in the `0700` directory (random name from `/dev/urandom`, collision retried, so a stale temp or planted symlink is never opened), written, fsynced, renamed over `session.json`, and the directory fsynced; the temporary file is removed on failure. A failed write therefore leaves the previous complete file in place, and a half-written session never appears under the real name. Identical JSON is not rewritten unless forced.
- **Single writer per profile.** `SessionLock::try_acquire` takes a non-blocking `flock(LOCK_EX | LOCK_NB)` on `$XDG_DATA_HOME/altrum/session.json.lock`, created `0600` and never deleted (the kernel drops the lock on exit; only a live `flock` matters). Lock held or lock file unopenable → `session_writable = false` and a notice ("tabs in this window will not be saved"); the instance still reads and browses, but never saves, renames or moves the session aside. Multi-instance policy: one writer, any number of read-only windows. `flock` is advisory; this protects against another Altrum, not against other programs or filesystems that do not honour it.
- **When.** `touch_session()` marks the session dirty if it is not already (the first unsaved change sets the time; later changes do not push it back). The event loop wakes at `min(notice deadline, session deadline)` and writes once 2 s (`SESSION_DEBOUNCE`) have passed since that first change; the write captures the state at that moment and the next change starts a new timer. Clean exit paths (`[×]`, WM close request, loop destroy) call `save_session(true)` synchronously. `restore_session = false` skips both load and save. A failed save is reported (stderr + notice) and the next change or close retries.
- Restored tabs are recreated lazily; the active tab loads immediately and background tabs settle without claiming to be loading, loading when first activated. incognito tabs, once a later phase adds them, will be excluded by construction.
- WebKit's own data lives under `$XDG_DATA_HOME/altrum/webkit/` in two contexts: `chrome/` (the privileged chrome WebView) and `sites/` (shared by all site tabs). Cookies, cache, local storage and HSTS state of sites live in `sites/`; deleting that directory resets site data. Both directories are created `0700` before the contexts are built.
- Phase 2 adds a third managed data file, `$XDG_DATA_HOME/altrum/altrum.db` (SQLite; history, bookmarks and download history), plus the bookmark export `bookmarks.html`; both are handled only by native code and are separate from WebKit's directories. Details, limits and recovery rules are in §10.1. Site WebViews never read or write any of them.
- Phase 3 extends the same managed area, all written only by native code: in `altrum.db`, schema version 2 adds the `instances` and `permissions` tables and `downloads.owner` (§12.3, §12.4); `diagnostics/` (`0700`, files `0600`) holds scrubbed local diagnostic reports and `exports/` (`0700`, files `0600`) readable exports (§12.1, §12.9); `webkit/blocking/` is where the compiled content filter is cached (§12.6). A private window is a **separate Altrum process** that never writes `session.json`, a history row or a download row, holds an ephemeral WebKit session, and uses the store for bookmarks only (§12.2). Website cookies, cache and storage remain only under `webkit/sites/`.

## 5. Phase 1 scope

Implemented:

- Native Tao window and real WebKitGTK site rendering through Wry.
- Terminal chrome: buffer-style tabs, prompt/omnibox, navigation controls, zoom/loading domain status, security label, bottom status line, key help, compact menu.
- Independent tab lifecycle: new, close, restore, duplicate, pin, reorder, activate, close last tab, up to 256 open tabs.
- Local omnibox suggestions: URL/search candidates, open-tab matches and direct URL detection. Configurable search engines. No remote suggestions.
- Procedurally generated, resize-aware ASCII artwork with configurable animation and density, plus `prefers-reduced-motion` support.
- Keyboard-first operation with capture-phase shortcuts and a find strip backed by WebKit's find controller.
- TOML appearance/search/artwork configuration and debounced + close-time session persistence.
- Site loads in new tabs from keyboard, mouse, and `target=_blank`-style window requests, rate-limited.

Deliberately deferred (not faked):

- Bookmarks, history UI, downloads manager, command palette, full settings UI, private windows, permission manager, cookie controls, tracker blocking, Vim modes, keyboard hint mode, reader/TTS, extensions, sync and accounts.
- Restoring scroll position, form state or navigation history across restarts.

## 6. Roadmap

Each milestone is independently testable and builds on the previous one.

| Milestone | Deliverable | Exit checks |
|---|---|---|
| **M1 — Phase 1 (delivered)** | Real single-window browser with terminal chrome, tabs, omnibox, new-tab artwork, find, zoom, config and session, plus the hardening pass. | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --locked`; debug/release builds; live rendering of at least one real HTTPS site; tab create/switch/close/restore/duplicate/pin/reorder; omnibox navigation; config reload/persistence; trust-boundary checks; session edge cases. |
| **M2 — Persistence and internal pages (delivered in Phase 2; see §10–§11)** | History and bookmark stores; internal pages for history/bookmarks/downloads/settings/about; downloads with explicit destination and progress; command palette; keybinding overrides in TOML; built-in selectable themes. | Restart round-trips; malformed data handling; palette commands execute the same command enum as chrome buttons; download completes to a chosen file. |
| **M3 — Privacy controls (delivered in Phase 3; see §12–§13)** | Private windows excluded from persistence (separate ephemeral process); per-site permission decisions for all eight WebKitGTK request kinds through a prompt, stored per origin and revocable; cookie policy and site-data controls; local content blocking; plus the delivered consent centre, outbound log, privacy signals, exports and expanded artwork. | Privacy tests prove private state is not persisted; permissions are never granted without an explicit answer or a stored decision and are revocable; blocking failures degrade gracefully and keep the previous rules. The roadmap's "visible indicator" for a permission in use was not built (WebKitGTK offers no reliable signal; §12.4). |
| **M4 — Power use and accessibility** | Configurable Vim navigation mode, link hint mode, tab groups/session manager, focus traps and screen-reader polish, keyboard-driven window layout presets. | Keyboard-only walkthroughs; focus never enters hidden WebViews; site keystrokes are not intercepted when they should not be. |
| **M5 — Packaging and porting** | Reproducible Linux packages (deb/rpm/Flatpak or AppImage), desktop file and icons, CI build matrix, Windows WebView2 backend, macOS WKWebView backend. | Clean-machine install and launch; native engine smoke tests per platform; documented codec and DRM differences. |

## 7. Phase 1 verification plan (as run after Phase 1.2)

1. `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --locked`, debug and release builds with `--locked` under the pinned toolchain (`rust-toolchain.toml`), plus `node --check`, `sh -n`, `bash -n` and `py_compile` for the embedded JS, launcher and e2e scripts. `cargo +1.92 check --locked --all-targets` confirms the declared MSRV.
2. Unit tests for navigation resolution and URL display, security labels, command validation, tab state transitions, popup budget, URL/asset policy, find correlation and request ids, config parsing and warnings, process-termination reasons, and session loading/sanitization/version ordering/backups/locking/atomic writing (**97 tests**).
3. End-to-end suite (`tests/e2e/run.sh`): the real release binary in throw-away profiles against local HTTP/HTTPS fixtures only, observing window titles, window count, the session file, web-process counts and in-page reports over local HTTP (**59 checks**); run on an X11 display and on a nested Xephyr display without a window manager.
4. Launch on X11 (Cinnamon/Muffin), capture window contents with `xwd`, and inspect new-tab, overlay, find and error-page screenshots.
5. Exercise the tab lifecycle (new, close, restore, duplicate, pin, reorder, switch, MRU), reload/hard reload, zoom, find (including rapid typing, navigation, tab switches, closing and reopening the strip, and a page-process crash with the strip open), omnibox navigation/search, and link opening in the running app.
6. Load real HTTPS pages, a self-signed HTTPS host, local `http://127.0.0.1` pages, redirects and failing requests; check title, URL, security label, loading state and notices.
7. Check that a site WebView has no `window.ipc`, `window.__altrumReceive`, `window.wry` or `window.webkit`, and probe scheme navigation, frames, pop-ups, permissions, cookies and `window.open()` behavior.
8. Check window management: minimize, maximize/restore, header drag, double-click maximize, edge-grip resizing, narrow-width layout, and the `ALTRUM_NATIVE_DECORATIONS=1` fallback.
9. Session edge cases (truncated, malformed, oversized, newer-version, backup naming, concurrent instance, credential scrubbing) and `run.sh` staleness handling.
10. Artwork: paired old/new CPU measurements per mode, visibility pause on tab switch/overlay/minimize, resize, frozen-frame pixel parity, and HiDPI backing store by inspection.
11. WebView resources: one web process per loaded site tab, background CPU, RSS and process exit as tabs close, crash handling without auto-reload, recovery via `Ctrl+R`.
12. Record startup, memory and CPU measurements on the release build, and document everything that could not be verified in this environment (see §9.4).

## 8. Phase 1 implementation notes

### Stack and pinning

- Rust 2021, `rust-version = "1.92"` (built and tested with 1.100.1; MSRV verified with `cargo +1.92 check --locked --all-targets` on rustc 1.92.0 (ded5c06cf 2025-12-08)). `rust-toolchain.toml` pins `channel = "1.100.1"` with `rustfmt` and `clippy`; its comments and the README give the update procedure (change the channel and the CI tag together, re-run the full check list, lower `rust-version` only after checking with that exact compiler). `Cargo.lock` is committed (266 packages); every build and check uses `--locked`.
- Dependencies: `tao 0.38.0`, `wry 0.58.2`, `gtk 0.19` (glib 0.22), `webkit2gtk 3` with feature `v2_40` (resolves to 3.1.0; used for `navigation_action()`, `tls_info()` and `connect_load_failed_with_tls_errors`), `serde 1.0`, `serde_json 1.0`, `toml 0.9`, `url 2.5`.
- System build dependencies: `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libjavascriptcoregtk-4.1-dev`, `libsoup-3.0-dev`, `pkg-config`, a C compiler. Tested with WebKitGTK 2.54.5 and GTK 3.24.49.
- Release profile: `opt-level = 2`, `lto = "thin"`, `codegen-units = 1`, `strip = true`. Release binary after Phase 1.2: 2,036,632 bytes (debug: ~104 MB).
- `.github/workflows/ci.yml` defines a single job on `ubuntu-24.04` that installs `libgtk-3-dev libwebkitgtk-4.1-dev`, installs the pinned toolchain (`dtolnay/rust-toolchain@1.100.1`) and runs fmt, clippy with `-D warnings`, tests, debug + release builds, and `node --check src/ui/assets/app.js` / `sh -n run.sh`. The workflow was authored here but **not executed on GitHub** (no runner access from this environment); the same commands, plus the e2e script syntax checks, passed locally.
- The Linux backend is the only backend: `src/app/mod.rs` fails compilation with an explicit message on other targets. Linux-specific code is confined to `browser/` (GTK/WebKit/webkit2gtk calls), `app/` (window, drag/resize, GDK key handler for site views), and `engine/` (engine name).

### Window, chrome layout and the GtkFixed minimum-size issue

- The Tao window is undecorated (`ALTRUM_NATIVE_DECORATIONS=1` turns on native decorations). Requested size 1280×820, minimum 720×480.
- Window controls `[–] [□] [×]` send `window` commands (`minimize`, `toggle_maximize`, `close`). Dragging the brand or the empty tab-strip area sends `drag_window` → `Window::drag_window()`; the eight edge/corner grips send `resize_window { edge }` → `Window::drag_resize_window(direction)`. South grips are hidden while the chrome is only the header or the header + find strip, because they would sit over the page. Double-clicking the brand or strip fill toggles maximize.
- `ToggleMaximize` reads `Window::is_maximized()` (Tao's cache, fed by GDK `window-state-event`) and calls `Window::set_maximized(!maximized)`. This was probed during the audit: the cached value matched GTK's live `is_maximized()` in every toggle, and a single click maximized/restored. After unmaximize on Cinnamon/Muffin the window manager restored the undecorated window to 1144×761 instead of its previous 1280×852; that geometry comes from GTK/Muffin, not from Altrum.
- **GtkFixed subclass (`browser::Canvas`).** wry positions a WebView in a `GtkFixed` by setting the WebView's size request to its bounds. GTK folds a window child's size request into the window's minimum size, so with a plain `GtkFixed` the window's `WM_NORMAL_HINTS` minimum became the largest WebView bound — at startup the full-window chrome (1280×852), which made maximize and grip resizing silently do nothing. `Canvas` subclasses `gtk::Fixed` and overrides `preferred_width`/`preferred_height` to return `(0, 0)`; children are still laid out at their requested bounds, but the window minimum comes from Tao's geometry hints (720×480). With this in place `[□]`, double-click, WM maximize and all grips work.
- `apply_layout()` (in `app/mod.rs`) is the single place that sizes the chrome and every site WebView:
  - `full` — active tab is the new-tab page, or an overlay other than `find` is open: chrome covers the whole window, site views are parked at a 1×1 off-screen rect.
  - `find` — active site tab + find overlay: chrome covers `0..header_h+find_h`, site view covers the rest. Leaving the find overlay clears find state; opening find requires an active site tab (ignored on new-tab).
  - `header` — active site tab, no overlay: chrome covers `0..header_h`, active site view fills below; inactive site views are parked at 1×1.
- `header_h` comes from the chrome's measured DOM height (sent as `ChromeHeight`) with a config-derived fallback used before the first measurement. `find_h` is measured from the find strip's bounding rect (`FindHeight`), clamped to 40–600 px, default 128.
- `raise_chrome()` re-stacks the chrome WebView above content whenever an overlay opens or the new-tab page is active.
- Tooltips are disabled: WebKitGTK renders `title` attributes as native GTK tooltips whose system theme clashes with Altrum's chrome. Controls use `aria-label` only.
- **Notices and the session deadline.** Notices (blocked navigation, blocked new window, pop-up rate limit, tab limit, TLS failure, failed load, print failure, session problems, startup warnings) expire after `NOTICE_TTL = 7 s`. The event loop waits with `ControlFlow::WaitUntil` at the earlier of the notice deadline and the 2 s session-save deadline; `on_deadline()` clears expired notices and writes the session when it is due and unchanged for 2 s.

### Trust boundary details

- **Two WebKit data contexts.** `WebContext::new(Some(dir))` is called twice: `chrome` (`$XDG_DATA_HOME/altrum/webkit/chrome`) and `sites` (`$XDG_DATA_HOME/altrum/webkit/sites`). Only `chrome` registers the `browser://newtab/` custom protocol, so site views literally cannot request it. Both directories are pre-created with mode `0700`; a failure to prepare them produces a startup notice. Consequence: two `WebKitNetworkProcess` instances exist (one per context).
- `browser::build_chrome` is the only WebView builder that installs an IPC handler, registers the custom protocol, and enables clipboard/JS evaluation hooks. Site views (`browser::build_content`) have no IPC handler, no custom protocol, `PermissionResponse::Deny` for every permission request, a new-window handler, a decide-policy handler, a URL-change hook and TLS/load-failure hooks. Wry's own `with_navigation_handler` is not used for site policy; `browser/` installs its own `connect_decide_policy`.
- The chrome protocol only serves a fixed asset table (`index.html`, `app.css`, `app.js`). `privacy::trusted_asset_path` rejects `%`-encoding and `.`/`..` segments before matching names, and the HTML response carries the CSP from `ui::content_security_policy()` plus `nosniff`/`no-store`/`no-referrer` headers.
- IPC is decoded into the closed `UiCommand` enum (`commands/mod.rs`); unknown commands, oversized payloads and out-of-range values (for example `find_height > 600`, `find_update` longer than 256 characters) are rejected or clamped. Chrome state is pushed as JSON snapshots (`ui/mod.rs`) consumed with `JSON.parse`, never as executable script.
- **Navigation policy (`browser::navigation_allowed`).** `privacy::is_allowed_site_url(uri) || uri == "about:srcdoc"`: `http`/`https` with a host, `about:blank`, and `about:srcdoc`. Anything else that reaches the decide-policy callback is ignored and reported as `BlockedNavigation` → notice `blocked navigation to \`<scheme>:\` — Altrum only loads http(s) pages`. Measured on WebKitGTK 2.54.5: the callback fires for main-frame and iframe loads and for `http(s)`, `about:blank`, `about:srcdoc`, `data:`, `mailto:` and `browser:`; it does not fire for `javascript:` or `file:` links. `frame_name()` was `None` for every probe, so the policy cannot distinguish top-level from subframe navigation; one flat policy is applied to both. That is why `data:` iframes are blocked (locally verified) and `about:srcdoc` is explicitly allowed so `srcdoc` iframes work.
- **Load events.** Wry's `on_page_load`/load-changed events and wry's `Started` mapping (commit) fire for main-frame loads only. `connect_uri_notify` on the WebKitWebView's `uri` property fires on commit, same-document navigation (fragment, `pushState`) and back/forward, which is why `EngineUrlChanged` is used to keep the omnibox URL current; it can fire with an empty URL while a load starts. `NetworkError::Cancelled` is ignored so stopping a load does not show a failure notice.
- **TLS.** `connect_load_failed_with_tls_errors` emits `EngineTlsError { tab_id, url, reasons }` (from the `TlsCertificateFlags`) and returns `false` so the load is not accepted. `site_security(view, url)` computes the label: for `https`, `Some((_cert, flags))` from `tls_info()` with empty flags → `Verified` (`tls`), non-empty flags → `CertError` (`tls!`), `None` → `HttpsPending` (`https?`); non-https URLs use `plain`/`local`/`blank`/`unknown`. There is no override path. Measured event order for a bad certificate: `EngineTlsError` → `EngineLoadFailed("Unacceptable TLS certificate")` → `LoadFinished("")` → `EngineUrlChanged(url)` → `LoadStarted(url)` → `LoadFinished(url)` (WebKit commits its error page). `on_load_started` therefore remembers when the current URL is already in `CertError` and restores `CertError` after `begin_navigation` resets the tab to pending; the notice is `cert error for \`<host>\`: <reasons> — refused, not bypassed`, and the duplicate failed-load notice is suppressed for the same URL. A later successful load of the same URL recomputes `Verified` normally. Restoring a tab with a `tls!` URL re-triggers the failure and shows `tls!` again.
- **Security labels (`navigation::Security`).** `unknown`, `local`, `blank`, `plain` (http), `https?` (HttpsPending), `tls` (Verified), `tls!` (CertError). `TabSet::begin_navigation` resets a tab to pending (https → `https?`) on a new navigation; `set_url_from_engine` updates the URL without losing an established https state; `set_security` applies engine results. The status bar shows the label verbatim with a dim style for `https?` and an accent bold style for `tls!`.
- **Omnibox display vs editing.** `navigation::pretty_url` removes credentials for display and keeps scheme, host, non-default port, path and query; the omnibox edit state uses the full URL. Session persistence uses `privacy::session_url` (validated http/https, host required, credentials removed).
- **Scheme outcomes measured on WebKitGTK 2.54.5:**
  - `browser:`, `data:`, `mailto:` and other non-web schemes requested by a page (link, `location.href`, iframe) are blocked by the navigation policy with a notice.
  - `file:` links and `location.href = 'file:…'` are refused by WebKit before the policy callback: nothing loads and no notice is shown (engine guarantee).
  - `javascript:` links run in the page's own JS context; WebKit makes no navigation decision for them. This is standard behavior and cannot reach the chrome or IPC.
  - `window.open('file:…')` / `window.open('data:…')` reach the new-window handler, are denied, and produce a `blocked new window to \`<scheme>:\`` notice; allowed URLs open a new tab and return `Deny`.
- **Pop-ups.** `App::open_in_new_tab(source, url)`: budget check (`PopupBudget`: 3 per source tab per 1 s window, refilling) → URL policy → tab limit → `end_overlay`, `add_page`, `sync`. A fresh tab (new-tab page) is created first so the existing enumeration/open path is reused; disallowed URLs and over-budget requests close it again and show a notice. Tabs opened by pages open in the foreground and never create native windows.
- **Permissions.** `with_permission_handler` on site views answers `PermissionResponse::Deny` for every request type. Live probe: audio capture rejected with `NotAllowedError`, `Notification.requestPermission()` → `"denied"`; `navigator.permissions.query` reports `"prompt"` for geolocation because WebKit's Permissions API does not reflect native deny decisions, so that particular probe is not evidence either way — the native handler denies.

### Keyboard

- Two input paths feed the same pure mapping `app::keys::shortcut_for`:
  - **Site focus**: `browser::install_site_key_handler` connects `key-press-event` on each site WebView's GTK widget and translates GDK keyvals to `Shortcut`, emitting the same app events as chrome shortcuts. Unmapped keys return `Propagation::Proceed` so pages keep them.
  - **Chrome focus**: `app.js` handles shortcuts in a document-level capture-phase keydown listener (plus overlay-specific handling for omnibox, find, menu and help), mirroring `shortcut_for`.
- Intentionally unmapped everywhere: `Ctrl+D`, `Ctrl+Shift+P`, unmodified typing keys, and anything not listed in the README shortcut table. There are no `Ctrl+1`…`Ctrl+9` selectors.
- `Tab`/`Shift+Tab` cycle tabs in MRU order unless `ctrl_tab_mru = false`; `Ctrl+PageDown`/`Ctrl+PageUp` always move in strip order. `Alt+Left`/`Alt+Right` are history only when Ctrl is not held.
- `UiCommand::Overlay { kind: Find, open: true }` goes through `App::open_find()`: when the find strip is already open this sends `UiEvent::FocusFind`, and the UI calls `focus()` + `select()` on the query field, so pressing `Ctrl+F` again lets the next keystroke replace the query instead of appending to it. (Earlier the open path short-circuited on `switch_overlay(Some(Find))` and never emitted `FocusFind`; fixed during the audit.)

### Find in page

- Backed by WebKitGTK's `FindController` with `CASE_INSENSITIVE | WRAP_AROUND`, `FIND_MATCH_CAP = 10_000`, `FIND_QUERY_MAX = 256` characters.
- WebKitGTK 2.54.5 does **not** emit `counted-matches`. It emits `found-text(match_num)` once with the total match count (or `u32::MAX` at the cap) and `failed-to-find-text` when there are no matches. A clear (`search("", …, 0)` + `search_finish()`) emits one terminal signal. Measurements showed that every `search`, `search_next`, `search_previous` and clear call produces exactly one terminal signal, in issue order (FIFO), even when counting takes seconds on a large page.
- **Correlation (`find/` + `browser::FindQueue`).** Request ids come from one process-wide monotonic `RequestIds` allocator shared by every `FindSession` and every `FindQueue`; ids are never reused while the process lives, so closing and reopening the strip, switching tabs and coming back, or starting a fresh overlay can never collide with an id still sitting in a WebView's FIFO. `FindQueue` (one per site WebView) holds the unanswered ids in issue order and tags each incoming `found-text`/`failed-to-find-text` with the oldest outstanding id (`FindMatches { tab_id, seq, count }`). `FindSession::apply(seq, count)` accepts an answer only for the id it is currently awaiting; stale, duplicated or unexpected answers are dropped, so a slow result from an earlier query, an earlier document, a closed overlay or an earlier visit to the tab can never overwrite the current count. A queue is capped at `MAX_FIND_PENDING = 1024` outstanding requests; new requests past that are refused until answers arrive. This FIFO attribution assumes WebKitGTK emits exactly one terminal signal per search/step/clear call (measured on 2.54.5); an unsolicited or duplicated engine signal would be attributed to the next pending call — the one case the id check alone cannot detect.
- Requests that move between matches (`step`) bump the id and wait for their own answer without changing the expected count for the current query. `navigation_started()` invalidates pending answers when the page changes; after a new document finishes loading, the open query is re-issued (`rerun`) with a fresh id and the UI shows `searching…` until that answer arrives (`no matches` if none).
- `drop_find_state()` issues a clear for the tab that owned the session (its answer is ignored because the session is gone); it runs when the overlay closes, when the active tab changes and when a tab closes, so highlights and overlay state cannot leak across tabs. Closing a tab also drops its view, find queue and pop-up budget.
- **Page-process death:** when WebKit reports that the site's web process terminated, the app calls `FindQueue::reset_after_process_death` (in-flight ids can never be answered) and, if the find strip is open on that tab, `FindSession::engine_reset()`, which keeps the query, clears the awaited id and count, and returns to `searching…`. Reloading the page runs `navigation_started()`/`rerun()` as usual, so the query is re-issued with a new id into the fresh WebView.
- In the UI (`app.js`): the input handler trims to 256 characters and coalesces updates in a `requestAnimationFrame`; `Enter`/`Shift+Enter` cancel the pending frame and flush the current query once before requesting the next/previous match. `renderFind` shows `searching…` while no answer exists for the current query, `no matches` for zero, and `10,000+ matches` at the cap. Reopening the find strip after closing starts empty (state was dropped); the strip stays open across navigations with the query preserved.
- Regression tests live in `src/find/mod.rs` and `src/browser/mod.rs`: stale and unexpected answers ignored, awaiting/step bookkeeping, pending flag cleared, query replacement, navigation invalidation and rerun, monotonic ids never reused across sessions, reopening a fresh session against the same allocator, `engine_reset` dropping pending answers until the rerun, the 1024-entry pending cap and queue reset after process death.

### Tabs, titles and session

- `tabs::TabSet` owns all tab state: ids, order, pinned flag, zoom, title, URL, security label, loading, closed-tab stack (`CLOSED_STACK_LIMIT = 25`), MRU order, and `next_newtab_name`. Operations live in `tabs/mod.rs` and are unit-tested without a display.
- `MAX_TABS = 256` (previously 64, which silently discarded tabs beyond that count at the session boundary). `new_tab`, `restore_tab`, `duplicate_tab` and pop-ups all check the limit and show a notice (`tab limit reached (256 tabs)`) instead of dropping data.
- **Title semantics**: `TabSet::finish_load(id, url, engine_title: Option<&str>)` — `Some("")` falls back to the domain; `None` keeps the existing non-empty title (restored tabs, or pages that never set one) or falls back to the domain. On `PageLoadEvent::Finished`, `on_load_finished` reads `browser::document_title(view)` and records `can_go_back`/`can_go_forward`.
- Restored tabs created in the background are passed through `TabSet::settle_background_loads(keep)` after activation, so they do not display a loading spinner for a load that has not started. The active restored tab keeps loading immediately.
- **Session persistence** is described in §4. Notes on the implementation: `build_session()` rebuilds the file from live tabs (`privacy::session_url` filter, active index, pinned, zoom, title); `save_session(force)` does nothing when `!session_writable` (newer-version file, lock held, lock/backup failure), skips work when the serialized JSON equals the last written value unless forced, and prints + shows a notice on a write error without swallowing it, so the next change or close retries. The debounced save is armed by `touch_session()` on state mutations that affect the session (tab add/close/switch/duplicate/pin/move, URL changes, title changes, load start/finish, zoom). `restore_or_new()` takes the profile lock first, then loads; a newer-version file, a held lock and a failed backup all gate writing through `session_writable`, and a malformed file is only moved aside when this instance owns the lock. `move_aside` never overwrites an existing backup; tests cover the `.invalid` → `.invalid.1` → `.invalid.2` sequence.

### Config

- `config::config_path()` is `$XDG_CONFIG_HOME/altrum/config.toml` (fallback `~/.config/altrum/config.toml`). On first run the commented `default.toml` is written there through `storage::write_private_file` (directory `0700`, file `0600`, temporary file + rename). It is not rewritten afterwards.
- `AppConfig::from_toml` validates field by field. Each invalid value pushes a human-readable warning and keeps the default for that field; a parse failure keeps the whole default config with one warning. `search.suggestions` accepts only `"local"`; any other value warns and is ignored. Unknown keys and tables are ignored.
- The UI receives config as JSON with camelCase keys (`#[serde(rename_all = "camelCase")]` on the serialized config structs); a unit test asserts the JSON key names the UI reads.
- Built-in themes: `carbon`, `mono`, `amber`, `phosphor`, `ansi`, `paper` (matched case-insensitively), each with optional `#rrggbb` overrides for the ten palette colors. When any color is overridden the palette label shown in the UI becomes `custom`, or `<name>+custom` when a base theme was named. Palette resolution and color parsing are unit-tested.

### Site canvas color

- `browser::SITE_BG` is white `(255, 255, 255, 255)`. wry passes the background color to the WebKit canvas, and a dark value made unstyled pages paint black text on a black background. The chrome keeps `CHROME_BG = (9, 9, 9, 255)`.

### New-tab artwork renderer

- The new-tab artwork is drawn into one persistent `<canvas class="art-canvas">` (Canvas 2D context created with `{ alpha: false }`, `aria-hidden="true"`). The old renderer built a `.art-line` of per-cell `<span>`s with `innerHTML` on every frame; that DOM parsing, style resolution and layout was the bulk of the chrome web process's CPU use.
- The renderer keeps the same `fieldValue` / `tierFor` / ramp / vignette maths, the same cell grid (`measureCell` from `.cell-probe`, columns 24–190, rows 8–56), the same readout text and the same config fields (mode, speed, density, glyphs, accent, fps, amplitude, horizon).
- **Drawing:** opaque background fill, cached font string + baseline (`artGeometry`, recomputed only when the font or line height changes) and cached tier palette (`artPalette`, read from the CSS custom properties so `app.css` stays the source of truth and recalculated only when colours/accent change). Per row, glyphs are accumulated into runs of one colour tier and flushed with a single `fillText`; spaces paint nothing and break a run. Backing store is `devicePixelRatio`-aware and resized only when the grid changes (resizing a canvas clears it). Resize events schedule one `resizeArtStage` per animation frame.
- **Freezing:** `mode = "static"`, `speed <= 0`, `fps <= 1` or `prefers-reduced-motion` render a single frozen frame at `t = 0` with accent off; a frozen frame was checked for pixel parity against the old renderer. A `prefers-reduced-motion` change listener re-renders and re-syncs the timer when the media query flips.
- **Not visible, not animating:** `shouldAnimateArt()` requires the new-tab tab to be active, no overlay open, the overlay element hidden and `document.hidden === false`. `syncArtTimer()` stops timer + RAF otherwise. The `visibilitychange` listener stops on hide (minimized window) and re-renders/re-syncs on show; `__altrumReceive` re-syncs on tab/overlay changes. The single `setTimeout` loop schedules the next frame with `max(16, 1000 / fps)` and stops itself if it wakes up in a non-animating state.
- **Measured effect** (paired old/new on the same VM): horizon 28.84 % → 14.67 %, radar 22.87 % → 15.80 %, stars 27.60 % → 15.41 %, static 0.99 % → 0.99 % of one core; an active animated new tab when hidden behind a site tab, an overlay or a minimized window measured 0.00–0.25 %. Before the change the same measurement gave 44.4–45.3 % for animated horizon and 2.15 % frozen. Details and the full table are in §9.3.

### WebView processes, crashes and reclamation

- **Isolation is unchanged:** one site WebView per site tab, all in the `sites` WebKit context, no IPC handler, no custom protocol. WebKitGTK gives each site WebView its own WebKitWebProcess, so each loaded site tab has its own process (measured ~188–190 MB RSS each); the chrome has its own, and there are two WebKitNetworkProcesses, one per data context.
- **Lazy creation:** a tab's site WebView is built on first activation (`ensure_view`); restored background tabs have no site process until visited. **Destruction on close:** closing a tab removes its WebView from `views` (and its find queue and pop-up budget); its web process exits, which was measured as total RSS falling 1091 → 902 → 714 → 528 MB while closing loaded site tabs. Nothing in Altrum suspends, discards or auto-unloads background tabs: they keep their process and memory, and use no measurable CPU while idle.
- **Crash hook:** `install_load_and_security_hooks` connects `web-process-terminated` and emits `AppEvent::EngineProcessTerminated { tab_id, reason }`, where `termination_reason_text` maps `Crashed` → `crashed`, `ExceededMemoryLimit` → `ran out of memory`, `TerminatedByApi` → `was terminated`, anything else → `ended unexpectedly`. `App::on_process_terminated` resets the tab's find queue, calls `find.engine_reset()` if the find strip is open on that tab, clears the loading flag, refreshes the window title and shows the notice `page process <reason> — press Ctrl+R to reload this tab`.
- **No automatic reload:** the tab keeps its URL and title and shows WebKit's terminated-process view (or the last frame) until the user reloads; `Ctrl+R` calls `load_uri` on the same WebView, which makes WebKit start a fresh web process and load the page again. This avoids reload loops on pages that crash deterministically. A dead network process was not handled specially; affected loads surface as normal load failures. Crash handling was verified live and is covered by the e2e suite (kill the site web process → no reload for 1.5 s → title kept → `Ctrl+R` restores two web processes and the title).

### Tests

`cargo test --locked` runs **97 unit tests** (the original 79 are all kept): navigation input resolution and URL display (URL vs. search, schemes, hosts, IPv4 with ports, international domains, credential stripping, non-default ports), security labels, tab lifecycle and ordering, pin/reorder/duplicate, tab limit, MRU cycling, title fallback, zoom steps, pop-up budget, command IPC validation, URL/asset policy and path traversal rejection, config parsing/defaults/warnings/round-trip, camelCase serialization shape, find-session correlation (stale/unexpected answers, step, navigation rerun, query replacement, fresh session against a shared id allocator, `engine_reset`, pending cap, queue reset after process death), process-termination reason texts, and session loading, sanitization, raw version inspection before tabs (newer integer/fractional, invalid, missing), tolerant per-record parsing with active-tab remap, limits, credential scrubbing, backup naming without clobbering, cross-process lock behaviour and atomic private writes with unique temporary files. The e2e suite adds 59 integration checks (§9.2).

## 9. Phase 1 verification results

### 9.1 Automated (pinned toolchain 1.100.1, `--locked`)

- `cargo fmt --all -- --check`: clean.
- `cargo clippy --all-targets --all-features -- -D warnings`: clean.
- `cargo test --locked`: **97 passed, 0 failed** (79 original + 18 added in Phase 1.2).
- `cargo build --locked` and `cargo build --release --locked`: clean. Release binary 2,036,632 bytes; debug ~104 MB.
- `cargo +1.92 check --locked --all-targets` with rustc 1.92.0: clean (MSRV 1.92 confirmed).
- `node --check src/ui/assets/app.js`, `sh -n run.sh`, `bash -n tests/e2e/run.sh`, `python3 -m py_compile tests/e2e/server.py`: all pass.
- `.github/workflows/ci.yml` was **not executed** here (no GitHub runner access); it contains the same steps as the local list.

### 9.2 Integration suite and live checks

**`tests/e2e/run.sh` (59 checks, local fixtures only, real release binary):** 59 passed, 0 failed both on an explicit Xephyr display (`DISPLAY=:98`, no window manager) and with `DISPLAY` unset (the script started its own nested Xephyr after probing the host display). The fixture server (`tests/e2e/server.py`, stdlib only) serves HTTP and a self-signed HTTPS endpoint on `127.0.0.1`; the driver reads only external observables (window title, big-window count, session file, WebKitWebProcess child count) plus the trust probe's report written over local HTTP.

- Redirect: `/redirect` 302 → `/target.html` commits and the title appears; the debounced session records the final URL.
- Trust probe: `canary=ok`; `ipc`, `recv`, `wry`, `webkit`, `webkit_message_handlers` all `undefined`; `fetch('browser://…')` and `fetch('file:///…')` fail; a `browser://` iframe never loads.
- Pop-ups: a real click on a full-viewport button running eight `window.open('/opened?n=i')` calls reports `popups_called=8`; the saved session holds the source tab plus exactly three `/opened` tabs, repeated polling stays at 4 tabs, and no second native window appears. Closing the three tabs (×3 `Ctrl+W`) leaves two web processes (chrome + one site).
- TLS: the self-signed HTTPS document never commits, the session remembers the failed `https://…` URL with no page title, and the chrome web process stays alive (2 web processes).
- Crash: kill the newest site WebKitWebProcess → 2 processes drop to 1, no new process appears for 1.5 s, title and URL are kept; `Ctrl+R` brings up a second process again and the title returns.
- Session file: version 1; `0600` file and `0700` directory; no `session.json.tmp.*` leftovers; `session.json.lock` exists.
- Restore: clean shutdown persists the active URL; relaunch restores that URL and window title.
- Concurrent instances: a second instance on the same profile maps its own window and browses to `/find.html`; after > 2× the debounce `find.html` never appears in the session, the session still holds only the lock holder's single tab and active URL; closing the second instance leaves the session unchanged and the lock holder running; the lock holder's tab survives its own shutdown and nothing from the read-only instance is written on exit.
- Newer-version session (`{"version": 99, …}`): fresh new-tab window, browsing works, the file is byte-for-byte identical after > 3 s and after the window closes, and no `session.json.invalid` is created.
- Malformed sessions: `{"version": 1, "tabs": [ truncated` → fresh window, moved to `session.json.invalid` with the exact bytes; a second bad file `not json at all #2` → fresh window, moved to `session.json.invalid.1` while `session.json.invalid` keeps the first bytes.

**Live checks driven with xdotool/xwd screenshots (X11 under Cinnamon/Muffin, release and debug builds):**

- New-tab page, prompt, hints and ASCII artwork (`horizon` animated and frozen, `radar`, `stars`, `static`); static-frame pixel parity between the old DOM renderer and the canvas renderer; resize to 1000×700 and 1280×852 giving 123×30 and 156×39 grids; themes; config warnings; `restore_session = false`.
- Visibility: new-tab active animated ~15–31 % of one core depending on VM load; site tab active 0.00–0.25 %; menu/omnibox overlay open 0.25 %; window minimized 0.25 %; restored new-tab page back to the animated figure.
- HTTP navigation with host:port, 302 redirect and 301→302 redirect chain, fragment links, `history.pushState`, back/forward; a refused/restricted port shows `could not load \`127.0.0.1:9\`: Not Allowed to use restricted network port`, WebKit's error page and no stuck spinner.
- Real HTTPS (`example.com` → `tls`, title "Example Domain"). Self-signed HTTPS → `tls!` label, notice `cert error for \`127.0.0.1:8443\`: untrusted certificate authority — refused, not bypassed`, "Unacceptable TLS certificate" error page, real page never loaded; after close and relaunch the restored tab again shows `tls!`.
- Credentials in a URL: omnibox display omits `user:pass`, `Ctrl+L` reveals the full URL, and the debounced `session.json` contains no credentials.
- Failed load, blocked navigation and blocked-window notices expire after 7 s.
- Trust boundary in a live profile: `window.ipc`, `window.__bowserReceive`, `window.wry` and `window.webkit` are `undefined`; `fetch('browser://newtab/app.js')` and `fetch('file:///etc/hostname')` fail; an iframe to `browser://` is blocked; `data:` top-level and `data:` iframe blocked with notices.
- Schemes from a page: `mailto:` blocked with notice; plain `file:` link does nothing (engine behavior); `window.open('file:///etc/hostname')` and `window.open('data:…')` blocked with `blocked new window to \`<scheme>:\`` notices and no new tab.
- Frames: two child frames plus a `srcdoc` frame render; child-frame title updates do not overwrite the main title; URL does not change when a child frame loads; a link with `target="named"` loads inside that frame only.
- Pop-ups: a page calling `window.open` 8 times produced 3 new tabs and 5 "opening tabs too quickly" notices; the newest tab became active; the debounced session recorded 4 tabs.
- Permissions: audio capture rejected (`NotAllowedError`), `Notification.requestPermission()` → `"denied"`. `navigator.permissions.query({name:'geolocation'}).state` returns `prompt` (the Permissions API does not reflect native deny); the native handler denies. Cookies set by a local page persist across restarts under `webkit/sites/`.
- Find: case-insensitive count with highlights (4), `searching…` then `10,000+ matches` on a 668 KB 160,000-match page, coalesced rapid typing, `Enter` next match, `Esc` clears and closes, reopening starts empty, `Ctrl+F` on an open strip re-selects the query (typing `beta`, `Ctrl+F`, typing `alpha` searches `alpha`). Navigation back while a slow `zed` count is pending discards the old result and reruns on the new page (`no matches`). The Phase 1.2 races (close + reopen, tab switch and return, rapid clear/replace, delayed/duplicated/missing/unexpected answers, navigation) are covered by the unit tests listed in §8; live checks covered the page navigation case and the crash-with-find case below.
- Crash with find open: killing the site web process while the find strip was open and then pressing `Ctrl+R` returned the strip to `searching…` and re-ran the query on the new page (screenshots `perf_res_find_before/after_kill/after_reload` in the working notes).
- Session: pinned + unpinned tabs, order, active tab, URLs, titles and zoom (90 % / 125 %) survive close and relaunch; truncated, malformed, non-object, oversized (9.4 MB) files are moved aside with bytes intact; repeated bad files get `.invalid.1`/`.invalid.2` without clobbering; a newer-version file stays byte-identical through navigation, debounced saves and close; concurrent instances behave as in the e2e suite. Files `0600`, directories `0700`.
- Window management: `[□]` maximize (1280×984) and restore, double-click maximize, drag move, edge/corner grips, layout at 720–1280 px widths, `BOWSER_NATIVE_DECORATIONS=1`.
- `run.sh`: touching `src/main.rs` made `./run.sh` print `sources are newer than target/release/bowser - rebuilding...`, rebuild with `--locked` and launch the new binary; `BOWSER_REBUILD=1` forces the same path.

### 9.3 Measurements (release build, 4-core VM without GPU acceleration)

The VM is noisy; paired A/B or relative figures are more reliable than single samples.

- **Startup to window mapped** (process start → first viewable top-level window, xdotool polled): fresh profile 186 / 220 / 221 ms; 5-tab restored session 216 / 189 / 221 ms. Time to first painted frame was not measured separately.
- **Artwork CPU** (fraction of one CPU core, `/proc` utime+stime deltas over 5–6 s, summed over bowser and its direct children):

  | Case | Before (old DOM renderer, paired) | After (canvas, paired) |
  |---|---|---|
  | `horizon` animated, 12 fps, new tab active | 28.84 % | 14.67 % |
  | `radar` animated | 22.87 % | 15.80 % |
  | `stars` animated | 27.60 % | 15.41 % |
  | `static` / frozen | 0.99 % | 0.99 % |

  Earlier baseline on another day with the old build: horizon animated 44.4–45.3 %, frozen 2.15 %. Re-sample of the current build on a quiet display: 15.7–19.5 % (horizon). When the new-tab page is not visible (site tab active, overlay open, window minimized): 0.00–0.25 %; restoring the new tab resumes animation. The paired runs alternated old and new binaries against separate fresh profiles on the same display.

- **Idle fresh new-tab window RSS:** 510–520 MB before Phase 1.2 (bowser ≈ 160 MB, chrome WebKitWebProcess ≈ 220 MB, two WebKitNetworkProcesses ≈ 68 + 66 MB); 540–545 MB re-measured after (main ≈ 180 MB, chrome process ≈ 225–230 MB, network ≈ 66 MB each). The artwork change targets CPU; RSS stays in the same range and is dominated by WebKitGTK.
- **After loading `example.com`** in one tab: ≈ 734 MB total RSS (main ≈ 162 MB, chrome web process ≈ 226 MB, the site's web process ≈ 200 MB, network processes ≈ 69 + 78 MB). Idle CPU once the page settles: 1 CPU tick in 5 s (≈ 0 %).
- **Six tabs** (5 site pages + a new tab): ≈ 1.51 GB total RSS across the main process, 6 WebKitWebProcesses and 2 WebKitNetworkProcesses; each loaded site tab's web process measured ~188–190 MB.
- **Closing loaded site tabs** one at a time: total RSS 1091 → 902 → 714 → 528 MB, the corresponding web processes exiting on each close. Background site tabs produced 0 CPU ticks while the new-tab page was active.
- **Restored 5-tab launch**, 3.5 s after launch: ≈ 712–716 MB RSS, 4 child processes (2 network + chrome web process + the active tab's web process), ≈ 20 % of one core over the following 4 s while the active tab finished loading.
- Method: RSS from `/proc/<pid>/status` (VmRSS) summed over the bowser process and its direct children; CPU from utime+stime deltas over 5–6 s. RSS counts shared pages per process, so totals overstate unique physical memory.

### 9.4 Not verified in this environment

- The GitHub Actions workflow on a hosted runner (commands were run locally instead).
- Native Wayland behavior and compositor-side move/resize/maximize paths (testing was on X11 under Cinnamon/Muffin or nested Xephyr/Xvfb).
- High-DPI scaling as a full layout check: the canvas backing store is `devicePixelRatio`-aware by inspection and design, but HiDPI was not exercised live (an earlier `GDK_SCALE=2` attempt showed clipping that is a Tao/Wry X11 limitation, not something Bowser controls).
- Multi-monitor placement.
- Audio/video playback and codec coverage.
- Printing: `Ctrl+P` calls WebKitGTK's print operation, which opens the native GTK dialog; the dialog flow was not exercised.
- Screen-reader accessibility.
- A live `prefers-reduced-motion` toggle: the frozen path was verified via `mode = "static"` and `speed = 0.0`; the media-query listener was checked by inspection only.
- A long-running memory soak beyond the snapshots above.
- A WebKitNetworkProcess crash, and filesystems where `flock` is unavailable or not co-operating.
- Sites requiring Chromium-specific APIs, Widevine/DRM, or pop-up opener handles.

## 10. Phase 2 implementation notes

Phase 2 adds persistence and productivity without changing the trust boundary: the same single privileged chrome WebView (`browser://newtab/`), the same closed `UiCommand` enum (extended, still `deny_unknown_fields`), the same site WebViews with no IPC and no custom protocol. Everything new that touches disk or OS resources lives in native code.

### 10.1 Persistence (SQLite store)

**Choice and justification.** History, bookmarks and download history live in one SQLite database, `$XDG_DATA_HOME/altrum/altrum.db`, through `rusqlite 0.44` with the `bundled` feature (the SQLite amalgamation is compiled into the binary; there is no system library dependency and no separate server). SQLite was chosen over JSON files or a hand-rolled format because Phase 2 needs: unique constraints (one history row per URL, one bookmark per URL), transactional multi-row import, indexed ordering by visit time, SQL-level `LIMIT`s for bounded UI queries, and durability on every commit. A single file with an explicit `PRAGMA user_version` also makes schema migration and the "newer file is left untouched" rule straightforward. The trade-off is the bundled C code (+~0.6 MB of binary) and `LIKE`-based search (see §10.1.4).

**Schema.** `SCHEMA_VERSION = 1`, stored in `PRAGMA user_version` (authoritative; the `meta` table exists for informational key/value pairs such as the creation time).

- `meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID`
- `history(id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visit_count INTEGER NOT NULL, first_visit INTEGER NOT NULL, last_visit INTEGER NOT NULL, scope TEXT NOT NULL, UNIQUE(url, scope))` with index `history_scope_last_visit(scope, last_visit DESC)`.
- `bookmarks(id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL, folder TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, updated INTEGER NOT NULL)` with index `bookmarks_folder(folder, title)`.
- `downloads(id INTEGER PRIMARY KEY AUTOINCREMENT, url, origin, filename, path, state, reason, bytes_total, bytes_received, started_at, finished_at, scope)` with index `downloads_started(started_at DESC, id DESC)`.

Times are Unix seconds (`history::now_unix`). `history.scope` and `downloads.scope` carry `normal` / `private`; every history query, delete, clear and prune filters on scope, and recording goes through one function, so a future private window can skip recording or use its own scope without a schema change. Phase 2 does not create private contexts.

**Opening, checking and recovery (`Store::open` → `(Option<Store>, StoreStatus)`).** `StoreStatus` is `Opened`, `Created`, `Recovered(message)`, `Incompatible(message)` or `Unavailable(message)`; `None` means persistence is disabled for this run and the message is shown on the new-tab, settings and about pages.

1. `symlink_metadata` on the path: anything that is not a regular file → `Unavailable`, untouched. Data parent is created `0700` if missing; failure → `Unavailable`.
2. `Connection::open` with `busy_timeout(3 s)`; `PRAGMA user_version` is read next. A corruption error on an existing file is classified `Corrupt`; other errors → `Unavailable`.
3. `version > SCHEMA_VERSION` → close immediately and return `Incompatible`: the file is not written, renamed, or given sidecars, and persistence is off for that run. This is the rule the e2e suite checks with a schema-99 database before and after the window closes.
4. Existing file with `version > 0` → `PRAGMA quick_check(1)` must return `ok`; an existing file with `version == 0` that already contains tables (a foreign database that happens to sit at `altrum.db`) → `Unavailable`, untouched. An empty version-0 file or a missing file is initialised as v1.
5. Pragmas: `journal_mode = DELETE`, `synchronous = FULL`, `temp_store = MEMORY`, `secure_delete = ON`. Failure to set the journal → `Unavailable`. (`secure_delete` overwrites deleted content, so "clear history" does not merely drop row pointers.)
6. `version == SCHEMA_VERSION` → `Opened`; otherwise `migrate` runs inside one transaction (`0 => SCHEMA_V1 + meta + user_version = 1` loop; every version below the current one has an arm) and commits, giving `Created` (new file) or `Opened` (migrated legacy). A migration failure → `Unavailable`, transaction rolled back.
7. `restrict_permissions(path)` chmods the database and any existing `-wal`/`-shm`/`-journal` sidecars to `0600`; the data directory is already `0700`.

`Corrupt` handling in `Store::open`: `storage::move_aside_append(path, ".invalid")` renames (hard-link-then-unlink with `EEXIST` retry) the bad file to `altrum.db.invalid` or the first free `.invalid.N`; any legacy `-wal`/`-shm` sidecars are moved to `altrum.db-wal.invalid` etc.; then a fresh database is created and `Recovered(message)` names the backup. If the backup cannot be made, **no** new database is created over the old file: `Unavailable`. The exact bytes of the old database are kept (e2e compares them).

**Rollback journal instead of WAL (the important decision).** The store was first written with `journal_mode = WAL`. A live probe of bookmark import found silent divergence: the import dialog is GTK's `FileChooserNative`, it starts in `$XDG_DATA_HOME/altrum` (where the export lands), and GTK opens and closes every file it lists to build its preview/metadata — including `altrum.db`, `altrum.db-wal` and `altrum.db-shm`. POSIX advisory locks (`fcntl`, which SQLite uses in WAL mode for the shared-memory locks) are dropped when the process closes *any* descriptor for the file, and the `-shm` mapping is what WAL coordination depends on. A second connection (another Altrum instance, or `sqlite3`/`sqlite_val` in a script) opening and closing the database then checkpointed and deleted the WAL, while the running Altrum kept writing into the unlinked inode: its transactions succeeded but never appeared in the visible `altrum.db`, and a later restart lost them. Deferring the checkpoint or holding locks differently does not fix a lock that the process's own libc drops on someone else's `close()`.

The fix is SQLite's default rollback journal: `journal_mode = DELETE` with `synchronous = FULL`. There are no long-lived sidecar files; locks are held only for the duration of a short transaction, every statement runs on the main thread, and an idle connection has nothing another process can invalidate. A concurrent instance waits on `busy_timeout` (3 s). The cost is one fsync per commit — measured at 123 µs median for a history visit on this VM — which is irrelevant at browser-history rates. Regression test `store::tests::database_locks_survive_folder_listing_and_another_connection_closing` performs the folder listing plus an independent connection opening/closing and asserts both that writes remain visible and that `PRAGMA journal_mode` is still `delete`; it was verified to fail when the journal mode is flipped back to WAL. **Do not reintroduce WAL.**

**Threading and concurrency.** `Store` is a cheap-to-clone handle over `Rc<RefCell<Connection>>`; clones share one connection and must stay on the thread that opened it. Everything runs on the Tao/GTK main loop thread; no connection is sent across threads. Each operation is a single statement or one explicit transaction (bookmark import, visit upsert, prune). `prune_downloads` and `prune_history` skip active rows. Two instances each hold their own connection to the same file; the e2e suite has two instances record history concurrently and checks `PRAGMA integrity_check` = `ok`, and the unit test `two_instances_share_one_database_safely` covers the same at the store level. There is no cross-process cache: a window builds its snapshot from the database when it renders an internal page.

**Startup order (`App::startup_persistence`).** `Store::open` runs before the first snapshot; then `mark_interrupted_downloads(now)` (rows in `downloading` → `interrupted`, reason "browser closed before the download finished", `finished_at` set if missing), `prune_downloads(500)` (finished rows beyond the newest 500), and `prune_history()` (rows whose `last_visit` is older than `retention_days`, unless 0). The seeded-profile probes confirmed that old rows are pruned at launch under the default 90 days; perf profiles set `retention_days = 0`.

**Limits.** `MAX_LIST_LIMIT = 500` clamps every list/search limit in the store; the UI pages ask for `INTERNAL_LIST_LIMIT = 300` rows; omnibox asks for 6 bookmarks and 6–8 history rows, capped at `OMNI_LIMIT = 24` suggestions overall; `MAX_DOWNLOAD_ROWS = 500`; `MAX_BOOKMARKS = 5000`; bookmark import `MAX_IMPORT_BYTES = 4 MiB`, `MAX_IMPORT_ITEMS = 10_000`.

#### 10.1.1 History recording

- One native function, `App::record_history(tab_id, url)`, called after a main-frame load commits (`EngineLoadFinished` → `finish_load` → `record_history(final_url)`), and from `EngineUrlChanged` for same-document navigations when the tab is not loading and the cleaned URL differs from `last_recorded[tab_id]`. Recording is skipped when `history.enabled` is false, no store is open, the tab is not a site tab, the tab's security is `CertError`, or the URL is not normalisable to a persistable `http(s)` URL (`privacy::session_url` strips credentials). A failed load never reaches `finish_load` with a successful commit.
- Title: the tab's normalised title (engine title or domain fallback). `EngineTitleChanged` calls `refresh_history_title(tab_id)`, which updates the row for `last_recorded[tab_id]` only, so a late title for a page you already left does not overwrite another row (`update_history_title_refreshes_only_the_recorded_page`).
- `Store::record_visit(url, title, scope, now)` upserts on `(url, scope)`: a new URL inserts `visit_count = 1`; an existing URL increments `visit_count`, keeps `first_visit`, updates `last_visit` and refreshes a non-empty title. Redirects therefore record only the committed target; reloads, revisits, fragment/`pushState` changes and back/forward to the same URL increment the existing row. After recording, `prune_history()` enforces retention.
- **TLS failure handling (`cert_failures: HashMap<u64, String>`).** WebKitGTK's event order for a bad certificate ends with a committed error page (`LoadFinished(url)` after `EngineTlsError`), which would have recorded the refused `https://` URL as a visit. `on_tls_error` stores the failed URL per tab. `on_load_started` keeps the marker only when the URL matches and the tab is not already loading a fresh attempt; `on_load_finished` with a marker ignores a finish for a different URL, otherwise finishes the load with `Security::CertError` and skips `record_history`, `touch_session` and find rerun; `on_url_changed` skips same-document recording while the marker exists. The marker is removed on tab close. Probe and e2e both confirm a refused-TLS URL leaves no history row.
- Retention: `prune_history()` deletes `last_visit < now - retention_days * 86400` (0 = keep forever) and runs after recording and when history settings change (`after_settings_applied`). `enabled = false` stops recording and keeps existing rows; pruning still runs. History search matches every whitespace-separated term against title or URL with `LIKE '%term%' ESCAPE '\'` (`%`, `_` and `\` in the term are escaped via `history::like_pattern`), ordered by `last_visit DESC, id DESC` with the requested `LIMIT`.

#### 10.1.2 Bookmarks

- `bookmarks/mod.rs` holds the pure rules: `normalize_folder` (trim each `/`-separated segment, collapse empties, each segment ≤ 48 chars, ≤ 8 levels, ≤ 128 chars total), `normalize_tags` (split on whitespace and commas, lowercase, de-duplicate, ≤ 16 tags of ≤ 32 chars, stored space-separated), and `BookmarkDraft::validated` (title ≤ 200 chars, falls back to the URL/host when empty; URL ≤ 4096 chars and `http(s)` only). URLs are unique in the table, so `Ctrl+D` on a saved URL edits the existing row; `store.save_bookmark` upserts by URL (or by id when editing) and refuses new rows past `MAX_BOOKMARKS` with `bookmark limit reached (5000); delete or export some first`.
- Search (`search_bookmarks`): every term must match one of `title`, `url`, `folder`, `tags` (`LIKE` with escaping); order is root bookmarks first, then folder, then title (case-insensitive).
- **Import/export (Netscape bookmark HTML).** `export_html(bookmarks, now)` writes `<!DOCTYPE NETSCAPE-Bookmark-file-1>` with nested `<DL><DT><H3>folder</H3>` structure built from the `/`-separated folder paths and `<DT><A HREF="…" TAGS="a,b" ADD_DATE="…">title</A>`; `parse_html(source)` is a tolerant scanner: it tracks `<H3>` folder nesting and ignores unknown tags/attributes, HTML-escapes/entities are decoded, entries without an `http(s)` URL are counted invalid, and parsing is capped at `MAX_IMPORT_BYTES` / `MAX_IMPORT_ITEMS`.
- `Store::import_bookmarks` runs the whole import in one transaction: existing URLs (including earlier duplicates inside the same file) are counted `skipped_existing`, invalid entries `skipped_invalid`, entries past the limit `limited`; a database error rolls the transaction back and adds nothing. `ImportSummary` renders as `{added} added, {skipped_existing} already present[, K skipped][, L over the limit]`. Import opens a native file chooser starting in `storage::app_data_dir()` — a path never comes from the chrome.
- Export path is `storage::bookmarks_export_path()` = `$XDG_DATA_HOME/altrum/bookmarks.html`, written with `storage::write_atomic` at `0600`.

#### 10.1.3 Downloads

- **Bridge.** `browser::build_content` attaches Wry's `with_download_started_handler` to every site WebView and connects WebKit's `decide-destination` signal; `DownloadBridge` (owned by `App`, shared by the handlers) holds the store handle, the settings (`ask`, `dir`), the runtime map of active downloads (`id → { webview/download, bytes_total, bytes_received, started_at, destination, state }`) and the next local id. Wry's own download handler would otherwise consume the event, so `with_download_started_handler` is mandatory, with `hook()` as the path for views created before the bridge existed.
- **Flow.** `decide-destination`: only `http(s)` URIs are accepted (others are rejected with a notice); the suggested name is sanitised; the destination is chosen as below; the response carries the final destination and the bridge records a `downloading` row. `download-started` (response `None`) attaches to the same id from the decide-time data (suggested name and total size are not returned by the started signal). Received bytes update the in-memory row and are persisted at state changes; the UI computes speed from consecutive byte deltas.
- **Destination.** `ask = true`: `gtk::FileChooserNative` titled "Save download", `set_do_overwrite_confirmation(true)`, initial folder `downloads.effective_dir()` (created if missing), initial name the sanitised suggestion; dismissal records `cancelled` / `cancelled by user`. `ask = false`: `create_dir_all(dir)` then `unique_destination(dir, name)` — `report final (1).txt`, ` (2)` … up to 10,000, never overwriting an existing file, directory or dangling symlink. Failure to prepare or use the folder records `failed` with `cannot use download folder {dir}: {error}`.
- **Filenames.** `downloads::sanitize_filename` takes only the last path component of the server's suggestion (both `/` and `\`), replaces control characters and `: * ? " < > |` with `_`, trims dots/spaces, strips leading dots, maps empty/reserved device names (`con`, `nul`, …) to `download`, keeps at most 16 characters of extension, and caps the name at 200 characters. The final chosen path is stored in the row and shown on the downloads page; a server name like `../../escape.sh` becomes `escape.sh` inside the destination.
- **Finish, failure, cancel.** On finish: a transfer with `total > 0 && received < total` is truncated → the partial file is removed and the row is `failed` with `transfer interrupted: received N of M bytes`; a missing file → `failed`, "the file was not written to disk". `cancel(id)` cancels the WebKit download, deletes the partial file and records `cancelled` (if it is no longer active, a notice says so). Completed rows keep state `completed`, final path and byte counts. A row left `downloading` at startup is marked `interrupted` (the partial file is left on disk); `prune_downloads(MAX_DOWNLOAD_ROWS)` removes old finished rows.
- **Opening.** `open_download(id, reveal)` looks the row up in the store, requires state `completed` and an existing file, and only then asks the desktop to open the file or reveal its directory (`xdg-open`); Altrum never opens, runs or executes a download by itself and never changes a file's executable bit.
- **No pause/resume.** WebKitGTK 2.54.5's `WebKitDownload` API has no pause or resume operation, so none is offered and the downloads page footer says so. Nothing is faked.
- **Pure helpers tested without GTK:** filename sanitisation, collision naming, `~`/absolute directory expansion (`expand_dir`, relative paths rejected with a notice), `fallback_dir() = ~/Downloads`, `origin_of` (`scheme://host[:port]`), state ↔ DB name round-trips.

#### 10.1.4 Search behaviour and its cost

`LIKE '%term%'` cannot use an index for the pattern itself; the `(scope, last_visit DESC)` index supplies the order, so a query that matches rows stops once `LIMIT` rows are collected, while a query with **no** match scans the whole `history` table. Measured at 50,000 rows in §11.3: 73 µs for a common term, ≈23 ms for a no-match term, linear in table size. This is accepted for Phase 2 (a local, bounded, main-thread pause of a few milliseconds at realistic sizes); FTS5/trigram indexes or a worker thread are the upgrade path and are not implemented. Matching is ASCII case-insensitive as SQLite's `LIKE` is by default.

### 10.2 Internal pages

- `internal::InternalPage` is `NewTab | History | Bookmarks | Downloads | Settings | About` (serialized snake_case as `internalPage`). `from_slug` / `slug` / `url()` (`browser://<slug>/`, with `newtab` for NewTab) / `title()`. `from_url` accepts only the exact forms `browser://<slug>` and `browser://<slug>/` with no userinfo, port, query, fragment or extra path; everything else is not an internal URL. `browser://newtab/` is the only origin registered with the chrome's WebKit context; history, bookmarks, downloads, settings and about are **views of the same document**, selected by the snapshot's `internalPage` field, never separate documents or network requests. The omnibox displays the canonical `browser://<page>/` URL for the active internal tab.
- `UiState` → `UiState` snapshot gained: `internalPage`, `internalQuery`, `history`, `bookmarks`, `downloads`, `bookmarkEditor`, `keymap`, `palette`, `omnibox`, `omniQuery`, `defaults`, `configPath`, `storage`, `themes`, `searchEngines`, `version`. Only the active internal page's rows are queried per snapshot (`INTERNAL_LIST_LIMIT = 300`); every string is rendered with `textContent`/text nodes (`el(tag, class, text)`), never `innerHTML`.
- The UI renders history (title, pretty URL, relative time, visit count, `[delete]`, `[clear all]` with an in-place two-step confirm), bookmarks (title, URL, folder, tags, `[edit]`, `[delete]`), downloads (state, progress bytes and speed, origin, path, reason, `[cancel]`/`[open]`/`[folder]`, and "Clear finished downloads" in the palette), settings (§10.5) and about (version, engine, config/data paths, storage status/schema/row counts, compiled defaults, warnings). Empty, filtered-empty and storage-unavailable states are distinct texts. Search boxes send `InternalSearch { page, query }` (debounced in the UI, clamped to 512 chars) and `Esc` clears them.
- The menu, keyboard help, status hints, tab strip and overlays live in the same document; an internal tab never gets a site WebView, and internal tabs are never written to `session.json`.

### 10.3 Command palette

- `Ctrl+Shift+P` (or the menu) opens the palette overlay. `App::palette_items()` builds `Vec<UiPaletteItem { id, title, category, shortcut, enabled }>` natively from current state; the UI (`renderPalette`/`filterPalette`) filters locally with a fuzzy subsequence match over `category + title` (category or title hits rank above shortcut-only hits), groups results under `[category]` headers, shows the bound chord, moves with arrows and runs on `Enter` by sending `PaletteRun { id }`. `Esc` closes.
- Categories and content: **Open tabs** (`tab.goto.<id>`, "Switch to: <title>", current marked); **Tabs** (`tab.new`, `tab.close`, `tab.restore`, `tab.next`, `tab.prev`); **Page** (`page.back`, `page.forward`, `page.reload`, `page.hard_reload`, `page.stop`, `page.find`, `page.zoom_in`, `page.zoom_out`, `page.zoom_reset`, `page.print`, `bookmark.current`); **Library** (`page.history`, `page.bookmarks`, `page.downloads`, `bookmark.import`, `bookmark.export`, `history.clear`, `downloads.clear_finished`); **Appearance** (`theme.<name>` for each built-in palette, current marked); **Browser** (`page.settings`, `page.about`, `help.show`, `settings.reset`, `shortcuts.reset`); **Window** (`window.minimize`, `window.maximize`, `window.close`). Titles for actions with a shortcut come from the same `Action::label()`/registry as menus and help.
- **Availability is contextual and enforced twice.** `palette_items` sets `enabled: false` for entries that cannot act now: Open tabs entries always; `tab.new` only below the 256-tab limit; `tab.close` needs an active tab; `tab.restore` needs a non-empty closed-tab stack; `tab.next`/`tab.prev` need more than one tab; every `page.*` site action and `bookmark.current` need an active **site** tab (`active_site`), with `page.back`/`page.forward` additionally needing history in that direction and `page.stop` needing a load in progress; `bookmark.import`, `bookmark.export`, `history.clear`, `downloads.clear_finished` need an open store (`has_store`); settings/about/help/reset and window entries are always available. The UI omits disabled entries. `App::palette_run(id)` re-checks the id against the fixed catalog and current state (it also handles `tab.goto.<id>` for a live tab and `theme.<name>` for a known palette) and then calls the same `App` handler as the menu, shortcut or inline button. It never evaluates JavaScript or accepts a shell/URL/path argument. "Clear all history…" and "Restore default …" run immediately; the two-step confirmations remain on the history/settings pages.
- `tab.new` is disabled at the 256-tab limit; `theme.<name>` applies through `SettingsPatch { theme }` (so it goes through validation and atomic save like the settings page). After a palette action the overlay closes, state is pushed, and a notice reports storage errors (e.g. `could not save settings: …`).

### 10.4 Omnibox

`App::omni_items(query)` produces `Vec<UiOmniItem { kind, tag, text, sub, input, tabId }>` locally, then dedups by lowercased target URL (first occurrence wins) and caps at `OMNI_LIMIT = 24`:

1. **Direct**: a non-empty query that is an internal page URL → `kind: "url"`, tag `altrum`, sub "open internal page · <title>"; otherwise `navigation::resolve` → `kind: "url"` (tag `url`) or `kind: "search"` (tag `search · <engine>`).
2. **Open tabs**: with an empty query every tab; otherwise tabs whose lowercased title, URL and pretty URL contain every query term. `kind: "tab"`, `tabId` set (selecting it switches to the tab). A tab's URL that duplicates the direct entry is dropped (direct usually comes first only if the typed text is the URL; otherwise the tab entry takes the URL key and history/bookmarks for the same URL are suppressed).
3. **Bookmarks** (non-empty query only): `search_bookmarks(trimmed, 6)` → `kind: "bookmark"`, tag `bookmark`, opened by URL.
4. **History**: `search_history(trimmed, 8, Scope::Normal)`, or 6 most recent rows for an empty query → `kind: "history"`, tag `history`, sub "<pretty URL> · visited N×".

The UI renders the ordered list with source labels, keeps selection on the input (arrow keys move it, `Tab` completes the text, `Enter` navigates, `Esc` closes); selecting a `tab` entry switches to that tab, `url`/`bookmark`/`history` entries navigate to `input`. Queries are clamped to `MAX_OMNI_CHARS = 512` and sent with `OmniboxQuery` only while the omnibox overlay is open; with no store (unavailable/incompatible) the bookmark and history steps are skipped. Nothing in this path uses the network.

### 10.5 Settings, validation and atomic config

- `config::AppConfig` (serialized camelCase for the UI) gained `history: { enabled, retention_days }` and `downloads: { dir, ask }` alongside the Phase 1 `theme`, `typography` (`fontFamily`, `fontSize`, `density`), `artwork`, `search`, `behavior`, and a `keybindings: BTreeMap<String, Vec<String>>`. Bounds: font size 10..22, density `compact|comfortable|roomy`, artwork speed 0..4, cell density 0.3..2.5, glyphs 2–32 chars, fps 1–30, amplitude 10..60, horizon 20..80, retention days 0..3650, download dir empty/absolute/`~/…` (≤ 1024 chars), theme font family 1..128 chars, ≥ 1 search engine with unique names and `http(s)` templates containing `{query}`, default engine must exist, `suggestions` only `"local"`. Out-of-range or invalid values in the file are replaced with defaults and reported as warnings; loading **never rewrites the file**.
- `SettingsPatch` is an all-or-nothing partial update (`theme`, `font_family`, `font_size`, `density`, `artwork`, `default_engine`, behaviour flags, `history_enabled`, `history_retention_days`, `downloads_dir`, `downloads_ask`; `deny_unknown_fields`, every string bounded). `App::update_settings`: clone config → `apply_patch` (validates every field; any error → notice `setting not changed: …`, nothing applied or written) → `next.save_to(config_path)` via `storage::write_atomic` (unique temp, `0600`, fsync, rename, dir fsync) → on success `self.config = next` and `after_settings_applied()`: pushes download settings into the bridge, prunes history, rebuilds the live keybinding registry from config, re-applies layout, pushes state. On write failure the notice is `could not save settings: …` and the old config stays active. So the order is validate → save → apply, and the running state and disk agree.
- `save_to` regenerates canonical TOML via `to_toml` (commented sections for every option; `[keybindings]` only when non-empty; custom palette colours emitted as overrides). Hand comments are therefore not preserved once the UI saves.
- `reset_settings` writes defaults for everything **except** keybindings (kept); `reset_keybindings` clears only keybinding overrides. Both persist through the same save path. The settings page shows storage state and warnings, and turns each control's invalid input into a native rejection with the field snapping back.
- Config warnings from launch (`incompatible` file values, bad keybinding entries, registry conflicts) are kept in `config_warnings` + `registry_warnings` and merged into the snapshot's `warnings` list. A completely unparsable `config.toml` starts Altrum with defaults and one warning; the file stays as it is until a save.

### 10.6 Configurable keybindings

- **Single registry (`src/app/keys.rs`).** `Action` is a 30-variant enum (`ALL` in fixed order): `new_tab, close_tab, restore_tab, next_tab, previous_tab, next_tab_linear, previous_tab_linear, focus_omnibox, command_palette, reload, hard_reload, stop, back, forward, zoom_in, zoom_out, zoom_reset, find, print, help, bookmark_current, history, bookmarks, downloads, settings, about, minimize_window, toggle_maximize_window, close_window`. Each has `id()`, `from_id()`, `category()` (Tabs, Address and search, Page, Browser, Library, Window), `label()`, `default_bindings()`, `site_only()` (the ones that only mean something on a site page). `Chord { ctrl, shift, alt, key }` with `parse`/`display`/`matches`; a non-F-key chord requires Ctrl or Alt, so plain typing keys cannot be bound and text fields keep working. `Registry` holds `BTreeMap<Action, Vec<Chord>>`, builds from config overrides (`from_overrides(&BTreeMap<String, Vec<String>>)`), lends `action_for(chord)`, `conflict_for(action, chords)` for the settings page, `primary_label`/`display_bindings` for menus/help/palette, and `ui_bindings()` — the compiled keymap sent to the chrome in every snapshot. `key_name_from_gdk` maps GDK keyvals for the site handler.
- **Defaults** (unchanged from Phase 1 except where Phase 2 adds actions): NewTab Ctrl+T; CloseTab Ctrl+W; RestoreTab Ctrl+Shift+T; FocusOmnibox Ctrl+L; NextTab Ctrl+Tab; PreviousTab Ctrl+Shift+Tab; NextTabLinear Ctrl+PageDown; PreviousTabLinear Ctrl+PageUp; Reload Ctrl+R, F5; HardReload Ctrl+Shift+R, Ctrl+F5; Back Alt+Left; Forward Alt+Right; Stop none; ZoomIn Ctrl++, Ctrl+=; ZoomOut Ctrl+-; ZoomReset Ctrl+0; Find Ctrl+F; Print Ctrl+P; Help F1; CommandPalette Ctrl+Shift+P; BookmarkCurrent Ctrl+D; History Ctrl+H; Bookmarks Ctrl+Shift+O; Downloads Ctrl+J; Settings, About, MinimizeWindow, ToggleMaximizeWindow, CloseWindow none.
- **Config overrides and conflicts (two-pass).** `from_overrides` first claims every chord explicitly listed in `[keybindings]` in config order (a later explicit override reusing a chord is dropped with warning `keybindings: \`{chord}\` for \`{id}\` is already used by \`{owner}\`; dropped`), then fills in each action's defaults that were not displaced by an explicit override, dropping a default that collides with another action's default/claimed chord with a warning. Result: an override **displaces another action's default** for that chord (so `bookmarks = ["Ctrl+D"]` removes Ctrl+D from `bookmark_current`), explicit overrides beat defaults, and defaults never fight each other. An empty list disables an action. Unknown ids and unparsable chords are warnings and ignored; limits are `MAX_BINDINGS_PER_ACTION = 8` and `MAX_CHORD_CHARS = 48`.
- **Changing from the settings page (`SetShortcut { action, bindings }`).** `App::set_shortcut` parses every chord, asks `Registry::conflict_for` whether any chord is already used by another action (if so: notice `shortcut not changed: {chord} is already used by {label}`, nothing changes — the settings page never displaces, unlike the file), otherwise updates the live registry, writes the new override map into the config and saves atomically. If the save fails, the live registry is rebuilt from the saved config (rollback) and a notice is shown. `ResetKeybindings` clears the overrides, rebuilds defaults and saves. `App::apply_registry_from_config` rebuilds the registry after any settings save.
- **One definition on every surface.** Site WebView focus: the GTK key handler installed by `browser` asks the same registry (via a shared handle) instead of a static table. Chrome focus: `app.js` receives `keymap` (action → chords) in every snapshot and matches the pressed key against it; help, hints, menu and palette labels all read that snapshot. Rebinding therefore changes every surface together, and there is no second chord table in JS. Text-editing keys inside inputs are never intercepted: handlers skip when focus is in an editable element (except overlay-level keys they own), and non-F-key chords cannot exist without Ctrl/Alt.
- The e2e suite checks file-driven overrides (`about = ["F2"]`, `history = ["F3"]`, `bookmarks = ["Ctrl+D"]`), displacement of Ctrl+H and Ctrl+D, and preservation of overrides across a canonical rewrite; unit tests cover parsing, defaults, conflict resolution, disabling, round-trips and `conflict_for`.

### 10.7 IPC additions and isolation review

- `UiCommand` (`commands/mod.rs`, `#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]`) gained: `OpenInternal { page }`, `InternalSearch { page, query }`, `DeleteHistory { id }`, `ClearHistory`, `BookmarkCurrent`, `EditBookmark { url }`, `SaveBookmark { id, title, url, folder, tags }`, `DeleteBookmark { id }`, `ImportBookmarks`, `ExportBookmarks`, `CancelDownload { id }`, `OpenDownload { id }`, `RevealDownload { id }`, `ClearFinishedDownloads`, `SetShortcut { action, bindings }`, `ResetKeybindings`, `OmniboxQuery { query }`, `UpdateSettings { patch }`, `ResetSettings`, `PaletteRun { id }`, plus `Shortcut { action }` for generated button labels. `MAX_IPC_BYTES = 64 KiB`, `MAX_INPUT_CHARS = 8192`, `MAX_FIND_CHARS = 256`, `MAX_OMNI_CHARS = 512`, `MAX_ID_CHARS = 64`, `MAX_BINDINGS_PER_ACTION = 8`, `MAX_CHORD_CHARS = 48`. Every variant is parsed into typed fields and unknown fields reject the whole command (unit-tested).
- Review notes: no new command carries a filesystem path, shell string, URL to "execute" or script. `OpenInternal` and `InternalSearch` take an `InternalPage` parsed from its slug, not a URL. `SetShortcut` takes an action id looked up in `Action::from_id`. `PaletteRun` takes an id revalidated in `palette_run`. `UpdateSettings` takes a typed `SettingsPatch` revalidated by `apply_patch`. Download commands take numeric ids looked up in the store. Import opens the chooser natively. `open_download`/`reveal_download` only act on completed rows. The site WebViews were not given any new handler or protocol; history, bookmarks, download records, settings and keymap are inserted into the chrome DOM as text.

### 10.8 UI notes

- `src/ui/assets/app.js` (≈3.3k lines) and `app.css` (≈1.8k lines) remain framework-free. The CSP is unchanged (`style-src 'self'`); no inline styles or scripts are introduced, dynamic styling goes through CSSOM/classes.
- Phase 2 controls drop `title` tooltips (WebKitGTK's native GTK tooltips clash with the terminal look); they use `aria-label` and visible text. Native `<select>` and number inputs need `appearance: none` and explicit chrome so they render as terminal cells.
- Overlays are still opaque full-window panels: `omni`, `menu`, `help`, `find`, plus new `palette` and `bookmark` (editor). The help overlay is generated from the keymap snapshot; the bookmark editor focuses the title, Tab order title → URL → folder → tags → buttons, Enter saves, Esc cancels.
- Destructive page actions use two-step inline confirmation keys (`clear-history`, `delete-bookmark:{id}`, `clear-finished`, `keybindings-reset`, `settings-reset`); the first press changes the button to a confirm label, the second within the UI's lifetime of that state performs it.
- Keyboard/IME quirks handled: Ctrl+Shift+letter arrives with a lowercase `key` and `shiftKey` true; Ctrl+Shift+Tab can arrive as `key === "Unidentified"` so `event.code` is consulted; WebKit may send a `LoadEvent::Finished` with an empty title (title fallback lives natively).

### 10.9 Tests

- `cargo test --locked` runs **151 unit tests**: 79 original + 18 Phase 1.2 + 54 Phase 2. Counts by module as reported by the test harness: app 13 (12 in `app::keys`), bookmarks 7, browser 9, commands 3, config 12, downloads 10, find 15, history 7, internal 2, navigation 12, privacy 5, storage 21, store 16, tabs 16, ui 3. New store tests: schema/permissions, empty v0 initialisation, foreign v0 untouched, directory at the path, corrupt recovery, newer schema untouched, history upsert/search/credentials/delete/clear/retention, scope isolation, title refresh, bookmarks CRUD/dedupe/search/limits, transactional import, download lifecycle/interrupted rows, corrupt-row degradation, two connections sharing a database, and the lock/journal regression. Config tests: defaults round-trip, invalid TOML, rejected values, history/downloads validation, duplicate engines, non-local suggestions, all-or-nothing patch, keybinding parsing, canonical round-trip, `save_to` permissions. Bookmark tests: URL validation, folders, tags, HTML entities, Netscape round-trip, tolerant parser. Download tests: traversal/forbidden characters, devices, length/extension cap, URL decoding, collision suffixes, symlink/existing-file safety, `~` expansion, origins, state names. Commands tests: representative parsing, unknown/malformed rejection, size limits.
- The e2e suite grew from 59 to **160 checks** in nine throw-away profiles (§11.2); `tests/e2e/server.py` gained `/redirect`, `/find.html`, `/popups`, `/opened`, `/trust`, `/report`, `/search`, `/download/report`, `/download/evil`, `/download/broken` and `/download/slow` fixtures, all local (`127.0.0.1`, HTTP/1.0 so transfers close deterministically).
- `.github/workflows/ci.yml` now has two jobs: `check` (as before, plus the new syntax checks) and `e2e` (Ubuntu 24.04, `libgtk-3-dev libwebkit2gtk-4.1-dev xvfb xdotool xclip openssl`, pinned Rust 1.100.1, release build, `unset DISPLAY; ALTRUM_BIN=target/release/altrum bash tests/e2e/run.sh`, 20-minute timeout). The workflow was authored here and not run on GitHub.

## 11. Phase 2 verification results

### 11.1 Automated (pinned toolchain 1.100.1, `--locked`)

Run on the final tree (docs changes only followed; the release binary was confirmed up to date by `cargo build --release --locked`):

- `cargo fmt --all -- --check`: clean (exit 0).
- `cargo clippy --all-targets --all-features -- -D warnings`: clean (exit 0).
- `cargo test --locked`: **151 passed, 0 failed** (79 original + 18 Phase 1.2 + 54 Phase 2); the test binaries for lib/main/doctests report 151/0/0.
- `cargo build --locked` and `cargo build --release --locked`: clean. Release binary 4,242,792 bytes (was 2,036,632 in Phase 1.2; the increase is the bundled SQLite amalgamation and the Phase 2 code/UI); debug binary 115,593,688 bytes.
- `cargo +1.92 check --locked --all-targets` with rustc 1.92.0: clean (exit 0), now including `rusqlite 0.44` / `libsqlite3-sys 0.41`; MSRV 1.92 confirmed.
- `node --check src/ui/assets/app.js`, `sh -n run.sh`, `bash -n tests/e2e/run.sh`, `python3 -m py_compile tests/e2e/server.py`: all exit 0.
- `.github/workflows/ci.yml` (jobs `check` and `e2e`) was **not executed on GitHub** — no runner access from this workspace. The `e2e` job's command line was reproduced locally instead.

### 11.2 End-to-end suite and live checks

**`tests/e2e/run.sh` (160 checks, local fixtures only, real release binary):** **160 passed, 0 failed, exit 0** on an explicit nested Xephyr display (1280×1024, no window manager), total run about 4–5 minutes. Log: `/tmp/opencode/live3/e2e_final.log` (outside the repository). The checks are grouped in throw-away XDG profiles:

- **Store / history (profile A):** database created, `user_version` 1, tables `bookmarks, downloads, history, meta`, `0600` file and `0700` directory; direct visit + 302 redirect target + second page recorded; revisits merge to one row with `visit_count` 3 and keep the title; a refused-TLS page is not recorded; no `https`, internal or empty-title rows; URL credentials never reach the database; "Clear all history" from the palette empties the table.
- **Internal pages:** `Ctrl+H`, `Ctrl+Shift+O`, `Ctrl+J`, `browser://settings` and `browser://about` switch to the history, bookmarks, downloads, settings and about views.
- **Bookmarks:** `Ctrl+D` saves title/folder/tags; `Ctrl+D` on the saved URL edits in place (one row, updated title); palette export writes `bookmarks.html` (`0600`, Netscape format); palette import through the native chooser keeps nested folders and tags, adds the second link, skips the duplicate URL (3 rows, one target row).
- **Palette / config (`0600`):** a palette theme entry rewrites `config.toml`; "Restore default settings" writes `carbon`; a second theme change persists; clear-history reaches the database.
- **Config file handling:** an invalid font size (`99`) on disk is not rewritten at load; the next UI save writes the validated `13` and keeps the valid download directory, `ask = false`, and keybinding overrides.
- **Keybindings from file:** `about = ["F2"]`, `history = ["F3"]`, `bookmarks = ["Ctrl+D"]`: F2 opens About, Ctrl+H no longer opens History, F3 does, Ctrl+D opens Bookmarks without creating or editing a bookmark. Overrides survive the canonical rewrite.
- **Downloads (`ask = false`):** 4096-byte attachment saved under the suggested name with the full body; collision saved as `report final (1).txt` and recorded under that name; `../../escape.sh` reduced to `escape.sh` inside the download directory; truncated transfer recorded `failed` with `transfer interrupted: received 1200 of 1048576 bytes` and partial file removed; slow transfer cancelled via the downloads page's `[cancel]`, recorded `cancelled` / `cancelled by user`, partial file deleted; five rows, none active, only three finished files in the directory.
- **Recovery:** corrupt database moved to `bowser.db.invalid` with identical bytes, fresh valid database in place, browser starts on new tab and records normally; schema-99 database leaves the browser working without persistence and the file byte-for-byte untouched with no backup rename, before and after close.
- **Retention / opt-out:** seeded old row removed at startup, fresh row kept; `history.enabled = false` stops recording while browsing works.
- **Two instances:** both record history into the same database, `PRAGMA integrity_check` = `ok`, only the session-lock holder writes `session.json`.
- **Omnibox (fresh profile, local search engine):** search uses the configured engine and is recorded; after a history visit, a bookmark and a closed tab, suggestions are `[search, history]` then `[search, bookmark]` with `ArrowDown` selecting/opening, a typed address opens directly from the first suggestion, `Escape` closes without navigating; a redirect still commits with its target title.

**Live checks during development (xdotool/xwd probes on the same nested Xephyr display, not all part of the automated suite):**

- The WAL divergence described in §10.1 was found and reproduced by probe (external connection open/close after GTK listed the data directory); after the switch to `journal_mode = DELETE`, the regression test passes and no WAL/SHM files exist for new databases.
- A self-signed HTTPS refusal leaves no history row, including through the stale finish/URL-change events of that tab; normal pages before and after are recorded.
- `ask = true`: the native "Save download" chooser pre-fills the sanitised name and configured directory; dismissing it records `cancelled` / `cancelled by user`; an unwritable destination records `failed` with `cannot use download folder …`; `[open]`/`[folder]` dispatch `xdg-open` only on explicit press (the desktop's reaction was not observable in the bare X session); "Clear finished downloads" removes non-active rows; a row left `downloading` by a killed process becomes `interrupted` at the next launch.
- Settings page: theme changes apply live and persist; an out-of-range font size is refused with a notice and nothing is written; "restore all settings" keeps keybindings; setting a chord updates help/menu/palette labels; a conflicting chord is rejected with `shortcut not changed: … is already used by …`; clearing a field disables the action; `F1` help reflects configured chords.
- Palette: fuzzy filtering by title/keyword/category, `[category]` headers, bound shortcuts shown, `Enter` runs, unavailable entries are absent on internal pages.
- 50,000-row seeded profile (`retention_days = 0`, `artwork.mode = "static"`): `history` page shows "300 entries" and "showing the most recent 300 — search to narrow…" while search finds older rows; omnibox `cobalt pigments` shows `[search · DuckDuckGo]` and eight `[history]` rows newest first (screenshots kept at `/tmp/opencode/perfapp/shots/{history_50k,omni_50k}.png`).
- Seeded 2023 rows were pruned at launch under the default `retention_days = 90`, confirming startup pruning on a real database (perf profiles therefore use `retention_days = 0`).

### 11.3 Measurements (release build, 4-core VM without GPU acceleration)

**Store (50,000 history rows and 2,000 bookmarks, database 12.75 MiB, seeded in 215 ms; 150 runs each; median with p95 in parentheses):**

| Operation | Time |
|---|---|
| History page list, `search_history("")` limit 500 | 624 µs (758 µs) |
| History list `"rust"` limit 500 | 1,499 µs (1,729 µs) |
| Omnibox history `"rust"` limit 8 | 73 µs (82 µs) |
| Omnibox history `"rust ownership"` (2 terms) | 107 µs |
| Omnibox history `"cobalt"` (rare match) | 104 µs |
| Omnibox history `"article 4999"` | 72 µs |
| Omnibox history `"zzzqqq"` (no match; full scan, worst case) | 22.7 ms (p95 26.2 ms, max 38.4 ms) |
| Bookmark lookup limit 6 over 2,000 rows (match or not) | 0.67–0.97 ms |
| All bookmarks (2,000 rows) | 4.2 ms (6.5 ms) |
| `list_downloads(500)`, empty table | 35 µs |
| `record_visit` (one `synchronous = FULL` commit) | 123 µs (149 µs, max 154 µs) |
| `prune_history` over 50,000 rows, nothing to delete | 53 µs |
| Export 2,000 bookmarks to Netscape HTML (329 KB) | 5.9 ms |

**Application (fresh profile vs. profile seeded with 50,000 history rows):**

- Window mapped after process start (3 runs): fresh **116 / 152 / 124 ms**, seeded **123 / 158 / 123 ms** — no measurable start-up penalty from the store at this size (Phase 1.2 measured 186–221 ms on a more loaded VM; numbers are not directly comparable across days).
- `Ctrl+H` from a new tab until the history page pixels changed: **395 / 399 / 349 ms** (4–5 polling steps at ≈70 ms each including `xwd` capture and diff), 300-row render.
- RSS on the seeded history page: main 185 MB + children 383 MB ≈ 568 MB total (one chrome web process, two network processes) — in the same range as a fresh profile; the 300 rendered rows add little.
- The VM is noisy; medians over 150 runs are reliable for the store figures, single-shot application timings less so.

### 11.4 Not verified in this environment (Phase 2 additions)

- GitHub-hosted CI runners for either job, including the new `e2e` job; it was only validated for YAML syntax and by running the same command locally.
- A real disk-full error during a download (truncated transfer, missing file and unwritable destination paths are tested); the GTK save dialog's overwrite-confirmation path; the actual desktop action after `[open]`/`[folder]` (only that `xdg-open` is invoked).
- Pause/resume of downloads: not supported by WebKitGTK 2.54.5's API, therefore not offered.
- Concurrent hand-editing of `config.toml` while the settings page writes it; more than two instances writing under heavy load (two are covered); migration from a real older schema (none exists yet; v0/foreign, v1 and newer-than-1 files are covered).
- Non-ASCII case folding in history/bookmark search (SQLite `LIKE` folds ASCII only).
- Wayland, HiDPI, multi-monitor, audio/video, native printing, screen-reader accessibility, live reduced-motion toggle, WebKitNetworkProcess crashes and `flock`-less filesystems remain unverified as in Phase 1 (§9.4).

## 12. Phase 3 implementation notes

Phase 3 — "Privacy, User Autonomy, Personalization and Reliability" — adds consent and diagnostics, an outbound-request log, genuine private windows, website permissions, cookie and site-data controls, local content blocking, privacy signals, an expanded artwork system, local-data exports, download ownership and recovery, and schema version 2 of the store. The trust boundary is unchanged: one privileged chrome WebView (`browser://newtab/`), the same closed `UiCommand` enum (extended, still `deny_unknown_fields` and 64 KiB), and site WebViews with no IPC handler and no custom protocol. Everything that touches the network, the disk, WebKit session state or OS resources is decided in native code; the chrome asks and displays.

New native modules are `src/consent.rs` (categories, authorization, diagnostic reports, outbound log) and `src/blocking.rs` (bundled rules, plans, status). `src/artwork.rs` holds the mode, preset and parameter tables; `src/browser/controls.rs` gained the permission handler, the cookie-policy and site-privacy appliers, the GPC/DNT script injector and the content-filter wrapper; `src/store/mod.rs` is at schema version 2.

### 12.1 Consent, diagnostics and the outbound log

- **Categories and defaults.** `consent::Category` has six variants — `UsageStats`, `PerformanceDiagnostics`, `CrashReports`, `ErrorReports`, `FeatureUsage`, `RemoteSuggestions` — in that fixed order as `Category::ALL`. Each has an id, label, description, recipient and retention string for the dashboard. They are the six booleans of `[consent]` in `config.toml` (snake_case), arrive in settings patches as camelCase, and every one defaults to `false`; a missing or unreadable `[consent]` table loads as all-off. Remote suggestions are a category of their own; the omnibox's local suggestions from history and bookmarks remain generated locally and are not a sharing category.
- **Authorization never grants on its own.** `consent::authorize(config, category) -> Authorization` returns `Disabled`, `TransmissionUnavailable` or `Allowed`; in this codebase it never returns `Allowed`, because no collection endpoint exists and none is invented. `CategoryState` (enabled flag plus `status_text()`) is what the dashboard shows: "disabled" when off, "transmission unavailable" when on. Switching a category on records the preference in `config.toml` and nothing is transmitted; switching it off is immediate because nothing was ever leaving. `DisableAllConsent` (palette: "Privacy: disable all optional data sharing") switches all six off in one validated settings patch.
- **Local diagnostic reports.** `DiagnosticReport` (format 1, camelCase, `deny_unknown_fields`) is built from live state and holds only: format, generated_at, altrum_version, engine, os, theme, artwork_mode, font_size, density, tabs_open, config_warnings, store_status, blocking_enabled, permission_grants, history_enabled, clear_on_exit, private_window and a fixed note. `sanitized()` clamps string lengths and strips control characters before anything is written. No URL, query, title, path, hostname, cookie or identifier is in it. `save_diagnostic` creates `$XDG_DATA_HOME/altrum/diagnostics` (`0700`) if needed and writes `diagnostic-<generated_at>.json` atomically with mode `0600`, adding `-<attempt>` (0–99) when the name is taken. `valid_diagnostic_name` accepts only names that start with `diagnostic-`, end in `.json`, are at most 96 characters of ASCII letters, digits, `-`, `_` and `.`, and contain no `..`; `list_diagnostics` keeps the newest `DIAGNOSTIC_LIMIT = 50`; `delete_diagnostic` refuses anything else, so no IPC command can reach outside that directory. Deleting a report and clearing all reports are two-step actions in the UI.
- **Outbound log.** `NetworkLog` is an in-memory `VecDeque` bounded to `NETWORK_LOG_LIMIT = 200` entries owned by `App`. An entry is `{at, initiator, destination, purpose, data, context, outcome}`; `Initiator` is `Browser`, `Website`, `WebKit`, `ExternalService` or `Diagnostic`; `destination` is `consent::origin_of(url)` — the `scheme://host[:port]` of an `http(s)` URL or `unknown`, never the path, query or fragment. Three call sites feed it: top-level navigations (`record_navigation`), submitted searches (`record_search`: destination is the search-engine origin, the query is never stored) and a diagnostic request (`record_diagnostic_unavailable`, outcome "transmission unavailable"). `visibility_notes()` travels with the log in the dashboard and states what the log cannot see: subresources a site requests (WebKitGTK exposes no hook to Altrum), WebKitGTK's own background traffic (safe-browsing checks if the distribution enables them, OCSP/CRL, media/GStreamer), and website-generated requests; and that the log is memory-only, cleared on exit or with its clear button. It is a transparency record of Altrum-initiated requests, not a packet capture.

### 12.2 Private windows

- **A private window is a separate process.** `Ctrl+Shift+N` (`Action::NewPrivateWindow`) or the palette's "New private window" calls `App::spawn_private_window`, which starts `current_exe()` with the single argument `--private`, stdio to null, in its own process group (`process_group(0)`) and detached; a short-lived reaper thread waits on the child. `app::run` recognises `--private` before anything else. There is no in-process incognito mode and no second window kind inside one process.
- **What the private process does not do.** It does not register in `instances` and sends no heartbeat; it neither takes nor reads the session lock, never loads or saves `session.json`, never calls `record_history`, and does not query history for omnibox suggestions. Because no history is recorded, there is no private activity for the history page, exports, retention or session restore to find. It does not run clear-on-exit (nothing persisted needs clearing). The window title is "altrum — private", the tab strip carries a `private` badge and the prompt hint reads "private window · history, cookies and site data are not saved · not anonymity".
- **What is ephemeral.** Site WebViews are created with Wry's incognito flag, which gives them an ephemeral WebKit website data manager: cookies, cache, local storage, IndexedDB and HSTS live only in that process and its web processes and disappear when it exits. Permission "always" decisions stay in the process's in-memory `permissions_cache` only — it starts empty and `on_permission_decision` never calls the store when private. `DownloadBridge::new(sink, None)` means downloads are tracked in memory only (negative ids, §12.3).
- **What persists, deliberately.** The store is still opened for bookmarks, and only bookmarks: bookmarking in a private window saves, and the bookmarks page and bookmark export work. Downloaded files remain in the download folder. Both facts are stated in the private window's wording.
- **Not anonymity.** The traffic is ordinary WebKitGTK traffic from the user's IP address with no proxy, VPN or Tor; visited sites and the network see it. Private and normal windows share no cookies or logins, but they do share the machine, bookmarks and downloaded files, and the kernel may page process memory to swap or include it in a crash dump. Altrum claims only that it keeps no history, session, cookie or permission data for the window and that its processes end with the window.

### 12.3 Downloads: ownership, orphans, ephemeral rows, schema v2

- **The Phase 2 failure.** Phase 2 marked every `downloading` row `interrupted` at startup. A second instance launching while another instance was still downloading therefore rewrote the live instance's rows and could prune them.
- **Schema v2 (`SCHEMA_VERSION = 2`).** One transaction takes an existing database from 0 → 1 → 2 (and gives a fresh database both steps); the v2 statements are `ALTER TABLE downloads ADD COLUMN owner TEXT NOT NULL DEFAULT ''`, `CREATE TABLE instances (id TEXT PRIMARY KEY, pid INTEGER NOT NULL, proc_start TEXT NOT NULL DEFAULT '', started_at INTEGER NOT NULL, heartbeat_at INTEGER NOT NULL) WITHOUT ROWID`, `CREATE TABLE permissions (origin TEXT NOT NULL, kind TEXT NOT NULL, decision TEXT NOT NULL, updated_at INTEGER NOT NULL, PRIMARY KEY (origin, kind)) WITHOUT ROWID`, and `CREATE INDEX instances_heartbeat ON instances (heartbeat_at)`. Existing rows and constraints are preserved; resulting `user_version` is 2 and the `meta` row `schema_version` says 2. The rollback-journal settings and the open/recovery rules of §10.1 are unchanged.
- **Instance identity and liveness.** A normal window registers an instance id `<pid>-<start_nanos>` in `instances` at startup with its pid, the `/proc/<pid>/stat` start token as `proc_start`, `started_at` and `heartbeat_at`. The event loop refreshes the heartbeat every `HEARTBEAT_INTERVAL = 30 s` and removes the row on a clean exit. `instance_alive(pid, proc_start, heartbeat_at, now)` judges a row: where `/proc` exists the pid must exist and its start token must equal `proc_start` when that token is non-empty (pid reuse is therefore not mistaken for the owner), and otherwise the heartbeat must be within `INSTANCE_STALE_SECS = 120`; where `/proc` is unavailable only `pid != 0` and a fresh heartbeat count. `register_instance` sweeps rows that are not alive (excluding itself) and rows older than 7 days.
- **Interrupted rows and pruning.** `mark_interrupted_downloads` now marks only `downloading` rows whose `owner` is not a live instance, including the empty owner of legacy rows and of a database written by another tool. `prune_downloads(MAX_DOWNLOAD_ROWS)` never removes a row owned by a live instance. Together these make the second-instance case safe: the owner's row stays `downloading` and is not pruned, while rows of a crashed owner are swept by the next launch (the e2e suite kills an instance mid-download and checks its row and instance entry at relaunch).
- **Ephemeral rows.** `DownloadBridge::new(sink, store: Option<Store>)`; `set_owner(instance_id)` and `set_settings(ask, dir)` configure it. When the store is absent — a private window, or a store that is unavailable or incompatible — rows live in an in-memory `Vec<DownloadRecord>` under negative ids allocated from `next_local_id` starting at -1. Progress, cancel, completion/failure and explicit `[open]`/`[folder]` work the same; the UI marks such rows `ephemeral` and prints "not saved to history"; nothing is written to the database and the rows vanish when the window closes. The files themselves stay in the download folder.
- **Association.** A download's id is assigned when WebKit's `decide-destination` fires, before the transfer starts, and every later signal (started, received, finished, failed) is attached to that id through the bridge's runtime map. Two simultaneous downloads of the same URL therefore get distinct ids, destinations and rows; the Phase 2 destination rules (§10.1.3) are unchanged.

### 12.4 Website permissions

- **Kinds (Phase 5).** `PERMISSION_KINDS` lists the eight request kinds Altrum names: camera ("Use your camera"), microphone, geolocation, notifications, pointer lock, device information, media keys (DRM) and clipboard ("Read your clipboard"). There is no generic `other` kind any more: a WebKit class Altrum does not name (including WebKit's own generic permission requests and newer classes such as install-missing-media-plugins or XR) is unknown to `known_permission_kind`, is denied without a prompt, and can never become a stored grant. `permission_label` and `known_permission_kind` are shared by native and UI.
- **Handler.** `install_permission_handler(widget, tab_id, sink, pending)` connects WebKit's `permission-request`: the request is registered in `PendingPermissions` under a fresh numeric id (from 1), its origin is taken from the view's current URL, the document generation (`DocumentEpoch`) is captured, and a probe in an isolated script world checks that the committed document has no embedded frames or embedded elements before `AppEvent::PermissionRequested { tab_id, id, document, kinds, origin }` is emitted while WebKit's request object is held unresolved. A view without an `http(s)` origin is denied immediately; a request from a page with embedded frames or elements is denied ("it came from a page with embedded frames, so the requesting origin cannot be identified reliably"), because WebKitGTK does not expose the requesting frame for these request types (Phase 5, §18.2); a document that changes while the probe is running is denied ("the page changed while the request was being checked"). The site WebViews still have no IPC handler; the prompt is UI in the chrome, and the answer comes back as `PermissionDecision { id, decision }`.
- **Decision order (`App::on_permission_requested`, Phase 5).** If the tab has closed, deny. Build the request's ticket `PermissionTicket { id, tab_id, document, origin }` and drop the request unless `ticket_is_current` holds: the tab still exists, its `DocumentEpoch` is still the document that asked, and the tab's committed URL still has that origin. The epoch is bumped when a load starts (any navigation, reload, same-origin navigation or fragment change that starts a load), when the web process terminates, and when the tab closes. If any requested kind is unknown, deny. Refresh the stored-decision cache from the profile database: when the database cannot be read (locked or unavailable) `permissions_verified` is false and no stored decision is honoured — the request is denied with a notice saying the stored permission decisions could not be verified. With a verified cache: if any requested kind is globally blocked (`[permissions] block_*` in config), deny immediately. If every requested kind is stored as "deny" for this origin, deny; if every requested kind is stored as "allow", allow; otherwise queue a `UiPermissionPrompt { id, origin, kinds, labels, tab_title }` for that tab. A prompt is shown only while its tab is active and only when no other overlay is open; prompts for a tab are a FIFO queue and a tab switch closes the prompt overlay without answering. On tab close the tab's queue is dropped with the WebKit requests denied; shutdown calls `deny_all`.
- **Answers.** The prompt offers `[allow once]`, `[always allow on this origin]`, `[deny]`, `[always deny on this origin]`; keyboard focus starts on `[deny]` and Tab/Shift+Tab cycle. `on_permission_decision` accepts an id only when it is the front of the active tab's queue for that tab, resolves the WebKit request once (`PendingPermissions::resolve(id, allow)` returns false if it was already answered or denied), re-checks the ticket in the same main-loop turn before calling WebKit's `allow()`, and for the two "always" answers writes `permissions(origin, kind, 'allow'|'deny', updated_at)` for each known kind — in normal windows only — and updates `permissions_cache` only when that write succeeds. If the write fails the decision applies to this request only, the failure is logged to stderr and a notice says so; nothing is granted from memory alone, and unknown kinds are never stored. "Allow once" is not remembered.
- **Origins and revocation.** `origin` is the exact canonical `scheme://host[:port]` of the top-level page; subdomains are not grouped and scheme and port distinguish origins. The settings page lists stored decisions with a label per kind. `RevokePermission { origin, kind }` deletes the row and the cache entry and notices "permission decision revoked: future requests from this site will ask again (a page already using the permission keeps it until it reloads)". `ClearPermissions` removes all stored rows. Revocation is future-only — WebKitGTK offers no way to withdraw a stream or notification a page already holds — and there is no in-use indicator.
- **Clipboard (Phase 5).** WebKitGTK 2.54.5 reports `WebKitClipboardPermissionRequest` when a page asks to read the clipboard. The class is not wrapped by the `webkit2gtk` crate version Altrum builds against, so `request_class_name` matches its type name and maps it to the `clipboard` kind; it then goes through the same prompt and storage path as every other kind. (Earlier phases recorded clipboard access as not wrapped; that was wrong for 2.54.5 and is corrected here. The class-name mapping is unit-tested; the end-to-end fixture `/clip.html` exists but has not been driven through the UI.)
- **Keyboard single-answer.** WebKitGTK delivers a button activation on `Enter` keydown and can re-activate on the following keyup once focus has moved to the next button. `app.js` therefore treats a mouse click (`event.detail !== 0`) as an immediate answer, while a keyboard activation (`event.detail === 0`) arms the answer (`pendingPermissionRelease`) and sends it on the next window `keyup` (capture phase, `preventDefault`/`stopPropagation`) or after a 250 ms fallback — one prompt, one answer, verified in the e2e suite by counting the fixture's `notify=…` reports.

### 12.5 Cookies, website data and clear-on-exit

- **Policy.** `[privacy] cookie_policy` is one of `allow`, `block_third_party` (the default since Phase 5), `block_all`, mapped by `apply_cookie_policy(manager, policy, itp)` to WebKit's `CookieAcceptPolicy::Always`, `NoThirdParty` or `Never` on the sites context's `WebsiteDataManager`, together with `set_itp_enabled(itp)` (intelligent tracking prevention, default on). There are no per-site cookie rules.
- **Inspection and deletion.** `fetch_website_data` asks WebKit for the origins with stored data; `data_kind_names(types)` translates the bitflags into cookies / storage / cache / hsts for the settings list. `DeleteSiteData { site }` calls `remove_site_data`, which removes every data type WebKit reports for that host; `RefreshSiteData` re-lists. `ClearData { category }` maps the seven `DataCategory` values to: `History` → `clear_history(Scope::Normal)` (refused with a notice in a private window or without a store); `DownloadHistory` → clear finished download rows (files on disk are kept, active rows are kept); `Permissions` → delete all stored decisions and clear the cache; `Cookies` → clear the cookie manager only; `Cache` → memory, disk and DOM cache; `WebsiteStorage` → local storage, session storage, IndexedDB, WebSQL, offline application cache, service workers, plugin data, HSTS and ITP/device-id salt; `Diagnostics` → delete the listed diagnostic files. Cache and storage clearing goes through `clear_website_data(manager, types, context, sink)`, which completes asynchronously and reports back as an event; cookies use WebKit's cookie manager. Every destructive action here is two-step in the UI, and none of them touches history (except `History`), bookmarks, download files, exports or permission decisions other than its own category.
- **Clear on exit (Phase 5.1 multi-instance protocol).** `storage::ExitCoordinator` coordinates every normal instance that uses the same profile via three owner-only (`0600`) files under `data/altrum/`: `exit-lock` (every live normal instance holds a shared `flock`; private windows never open it), `exit-close.gate` (an exclusive `flock` that serialises close decisions) and `clear-on-exit.pending` (a marker meaning “a clear is owed”). In `request_close()` a normal window takes the gate, drops its shared lock and tries a non-blocking exclusive lock on `exit-lock`. If that fails, another normal window is alive: the closer marks the pending file when its own `clear_on_exit` is on, drops the gate and exits without clearing. If it succeeds, this is the **last normal window**: it checks its own `clear_on_exit` and the pending marker; if either asks for a clear, it writes the marker first (so a crash mid-clear cannot lose the request), then sets `clearing_on_exit`, shows "clearing cookies, cache and site storage before exit…" and calls `clear_website_data` for all website data types under the context "exit". The exclusive lock is held until the completion event, so a new instance starting meanwhile blocks in `ExitCoordinator::acquire()` before WebKit starts. On success the marker is removed and `finish_exit()` runs (`save_session(true)`, `shutdown_instance()`, `should_exit = true`). On an engine-reported failure — or if the marker cannot be written or the gate/lock/pending state cannot be checked — the window does **not** exit: it shows a notice, releases the exclusive lock and re-joins the shared set, and a failed clear leaves the marker in place so the next close retries. If coordination could not be established at startup (`exit_coord_error`), a close is refused only when this window's own `clear_on_exit` is on or a pending marker exists; otherwise it closes as before. The path runs on the normal close routes only (window button, window-manager close, palette close); a crash, `SIGKILL` or `SIGTERM` is not guaranteed to run it (a crash leaves the marker for the next last-window close), and the UI does not claim otherwise. `storage::tests::exit_coordinator_clears_only_for_the_last_normal_window_and_survives_retries` covers shared/exclusive/gate/pending behaviour and `0600` modes; the e2e suite drives two real instances on one profile.

### 12.6 Content blocking

- **Rules are local and bundled.** `src/blocking.rs` defines `CATEGORIES`, four `RuleCategory` entries with id, label, description, the Standard flag, and the bundled host lists: "Analytics and trackers" (12 hosts: google-analytics.com, googletagmanager.com, scorecardresearch.com, hotjar.com, mixpanel.com, segment.io, amplitude.com, matomo.cloud, quantserve.com, chartbeat.com, fullstory.com, clarity.ms), "Advertising" (12 hosts), "Vendor telemetry" (6 hosts) and "Social widgets" (9 hosts). `standard` enables trackers, advertising and telemetry (30 hosts); `strict` enables all four (39 hosts); `custom` enables the categories whose `block_*` flag is set. Nothing is downloaded, fetched or updated at runtime, and no subscription URL exists. `PRESETS = ["standard", "strict", "custom"]`, `valid_preset`, `active_flags`.
- **Plan and JSON.** `build_plan(config) -> BlockingPlan { active, json, rule_count, preset, fingerprint, … }` turns the enabled categories into WebKit content-blocker JSON: each host becomes a host-boundary `url-filter` (the unit test asserts that the generated rules contain no disjunction and no escape character, and that host boundaries do not match look-alike suffixes). `fingerprint` identifies the exact rule set so an unchanged plan is not recompiled. `category_rule_count(index)` supplies per-category counts.
- **Exceptions.** `normalize_exception(raw)` reduces user input (scheme, path, port, case, whitespace) to a bare hostname and rejects anything that is not one; `normalize_exceptions` applies the cap `MAX_EXCEPTIONS = 256`. `host_is_exempt(host, exceptions)` matches a host and its subdomains only, and `is_exempt(url, config)` is the per-view test. Exceptions are stored in `[content_blocking] exceptions` in `config.toml`.
- **Compilation and application.** `ContentFilter` (in `src/browser/controls.rs`) owns the compiled `WebKitUserContentFilter` pointer and its fingerprint; its `Drop` unrefs the filter, and replacing a filter unrefs the old one once. `install` saves the JSON through `webkit_user_content_filter_store_save` into `$XDG_DATA_HOME/altrum/webkit/blocking` and waits for the compiled filter up to `FILTER_COMPILE_TIMEOUT = 1500 ms`. `apply(view)` removes existing filters from the view's user-content manager and adds the compiled one; `remove_from(view)` removes them for an exempt page. `uninstall()` drops the stored filter when blocking is turned off.
- **When it runs.** `App::apply_blocking_plan()` is called at startup and after a settings change: it rebuilds the plan; when the fingerprint or the active state differs it installs or uninstalls. Success replaces `self.blocking_plan`; failure (`self.blocking_note = "Content filter could not be compiled: {error}"`) keeps the previous plan in effect and the dashboard says so. Each site view gets the filter at creation if it is active and the URL is not exempt, and on every URL change the filter is applied or removed accordingly. The status snapshot (`UiBlocking`) is derived from the plan that is actually compiled: rule count, preset, per-category counts and checks show the configured flags, and when nothing is compiled the page says "No rules are in effect." There is no blocked-request counter — WebKitGTK exposes none — and the dashboard states that instead of estimating.

> **Partly superseded by §14.6.** The bundled host counts and rule totals
> below are the Phase 3 figures; Phase 3.1 extended the lists to 100/118 rules.

### 12.7 Privacy signals and connection controls

`[privacy]` holds `preset`, `cookie_policy`, `itp`, `clear_on_exit`, `gpc`, `dnt`, `webrtc` and `https_first`. Phase 5 defaults (the "standard" preset): `preset = "standard"`, `cookie_policy = "block_third_party"`, `itp = true`, `clear_on_exit = false`, `gpc = true`, `dnt = false`, `webrtc = true`, `https_first = true`. The "strict" preset adds `clear_on_exit = true`, `dnt = true`, `webrtc = false`; "maximum" additionally sets `cookie_policy = "block_all"`; changing any individual privacy switch afterwards labels the file `custom`. Changes since Phase 5.1: there are **no** `dns_prefetch` or `hyperlink_auditing` switches; those two switches were removed because WebKitGTK ignores them (see "Site settings" below). A config file that predates Phase 5 keeps every explicit value it has and any named preset that contradicts its effective values is reconciled to `custom` with one warning, without rewriting the file; an explicit `custom` stays `custom`. Loading never saves. See §18 for the preset mechanics.

- **GPC and DNT.** `gpc_dnt_script(gpc, dnt) -> Option<String>` returns `None` when both are off and otherwise a fixed IIFE that defines `navigator.globalPrivacyControl` as `true` (when GPC is on) and `navigator.doNotTrack` and `window.doNotTrack` as `'1'` (when DNT is on), all `enumerable: true, configurable: false`, inside `try { … } catch (e) {}`. `apply_gpc_dnt(view, gpc, dnt)` calls `remove_all_scripts()` on the view's user-content manager and adds at most this one `UserScript` at document start. It is the only script Altrum injects into site pages, it contains no user input, and pages already loaded need a reload to see a change. WebKitGTK has no API to add an HTTP `Sec-GPC` or `DNT` header, so none is sent; the signals are signals a site may ignore, not controls.
- **Site settings.** `SitePrivacy { webrtc }` is applied by `apply_site_privacy(view, privacy)` to WebKit's `enable_webrtc` setting only. The DNS-prefetch and hyperlink-auditing setters were removed from the code in Phase 5.1: `webkit_settings_set_enable_dns_prefetching()` is deprecated since WebKitGTK 2.48 and does nothing (its getter always reports `FALSE`), and `webkit_settings_set_enable_hyperlink_auditing()` is deprecated since 2.50 and does nothing because auditing is always enabled. A click on a `<a ping>` link sent its `POST` on 2.54.5 even with the old config value `hyperlink_auditing = false`. `RawPrivacy` still parses both old keys so old files load; each present key produces a warning that it is ignored, it is never written back, and the settings UI shows a read-only engine-limits note instead of switches.
- **Not offered.** WebKitGTK 2.54.5 exposes no usable setting for referrer-policy control, DNS-over-HTTPS/secure DNS, DNS prefetching, hyperlink auditing, speculative loading or automatic website connections; no toggle for them is shown and none is simulated.
- **HTTPS-first.** When `privacy.https_first` is on, an `http://` URL that is being navigated to (typed, opened from the omnibox, a bookmark or a link that reaches the loader — not a search URL) is rewritten to `https://` and the original is remembered per tab in `https_fallback`. If that https load fails with an error that is not a certificate failure, the original `http://` URL is loaded once; certificate errors are never downgraded and still show the TLS refusal page. What loads is what history records. Since Phase 5 the rewrite is skipped for URLs where it would only break things (`navigation::https_first_applies`): loopback, RFC 1918 private, link-local, unspecified, broadcast, multicast, 0/8, 100.64/10 and 240/4 IPv4 literals, IPv6 loopback/unspecified/multicast/unique-local/link-local and IPv4-mapped private addresses, single-label hostnames, and names ending in `.localhost`, `.local`, `.localdomain`, `.internal`, `.home.arpa`, `.lan` or `.home`.

### 12.8 Artwork: twenty modes, parameters, presets and the picker

> **Superseded by §14.** Phase 3.1 replaced the twenty-mode catalogue, its
> sixteen parameters, the picker and the renderer described here; the text
> below is kept as the Phase 3 record.

- **Modes.** `artwork::MODES` lists twenty modes in picker order: the four kept from earlier phases — `horizon`, `radar`, `stars`, `static` — and sixteen new ones: `matrix`, `hyperspace`, `torus`, `waves`, `terrain`, `vortex`, `rain`, `fire`, `plasma`, `life`, `glitch`, `orbit`, `fractal`, `tunnel`, `aurora`, `moire`. `ModeInfo` carries the id, label, description and parameter specs; `mode(id)` and `valid_mode(id)` look them up. Every mode is a Canvas 2D renderer in the embedded `app.js`; all imagery is generated locally, with no network access, external asset or font.
- **Parameters.** Sixteen modes carry one mode-specific parameter each, stored in `[artwork.params]` under the key `<mode>.<param>`: `matrix.fall` 0.2–3.0 (default 1.0), `hyperspace.stretch` 0.4–3.0, `torus.twist` 0.3–2.5, `waves.frequency` 0.3–3.0, `terrain.roughness` 0.2–2.5, `vortex.twist` 0.3–2.5, `rain.slant` 0.0–2.0 (default 0.5), `fire.heat` 0.3–2.0, `plasma.scale` 0.3–3.0, `life.density` 0.1–0.9 (default 0.3), `glitch.chaos` 0.2–2.0, `orbit.tilt` 0.2–2.0, `fractal.zoom` 0.4–2.0, `tunnel.depth` 0.3–2.5, `aurora.curtain` 0.3–2.0, `moire.interference` 0.3–2.0. `param_key`, `validate_param`, `default_params` and `MAX_PARAM_KEYS = 64` back the validation: an unknown mode or parameter, a non-finite value or one outside the range becomes a config warning (`artwork.params: …; ignored`) and the default is used. The set of keys is fixed, so a config file can choose values but not add arbitrary keys.
- **Presets.** `PRESETS` holds four built-in starting points applied as whole settings, not as a mode: Terminal (`matrix`, speed 0.8, density 1.0, 12 fps, accent on), Neon (`tunnel`, 1.5, 1.4, 18 fps), Minimal (`rain`, 0.6, 0.7, 10 fps, no accent), Chaos (`glitch`, 2.0, 1.5, 24 fps). `preset(id)` returns them; they are ordinary settings once applied.
- **Random selection.** `random_mode(exclude)` draws a mode from a small counter-and-time-based generator, never `static` and never the current mode, so "shuffle" always changes the animation. `[artwork] shuffle_on_launch = true` makes a normal launch pick a random animated mode; a private window does the same without saving it.
- **Config.** `ArtworkConfig` keeps its Phase 1/2 fields (`enabled`, `mode`, `speed`, `density`, `glyphs`, `accent`, `fps`, `amplitude_pct`, `horizon_pct`, `shuffle_on_launch`) and adds `params`; defaults: enabled, `horizon`, speed 1.0, density 1.0, glyph ramp ` .:-=+*#%@`, accent on, fps 12, amplitude 34, horizon 63, no shuffle, empty `params`. Older config files without the new fields load unchanged; unknown mode ids and parameters are reported as warnings and fall back to defaults rather than being rewritten silently.
- **Picker and preview (`app.js`, `buildArtPicker` / `buildArtParams` / `paintArtSample` / `syncArtPreview`).** `browser://settings` shows every mode as a card with a static preview thumbnail (a 240×72 canvas drawing 48×13 cells, painted once at its own nominal state — no animation loop per card), its description and an `[x]` on the selected mode. The selected mode has a larger live preview (96×20 cells) that animates at most 12 fps and only while the settings page is showing, the window is visible and reduced motion is not requested. Cards and the live preview stop animating when the settings page is inactive, the window is hidden or minimised, the mode is `static`, `speed <= 0`, `fps <= 1`, reduced motion is set or `enabled` is false. Alongside them: the global controls (enabled, speed, fps, density, glyph ramp, accent, amplitude, horizon, shuffle on launch), the selected mode's parameter row when it has one, the four presets, `[shuffle random mode]` (`ArtworkRandom`) and a two-step `[reset artwork to defaults]`. Changes apply immediately where the canvas is live and are saved through the same validated settings patch and atomic config write as everything else.
- **Renderer discipline.** The canvas renderer uses one persistent cell buffer per surface, reuses it between frames with no per-frame allocation, caps the frame rate at the configured fps, resizes its backing store for the device pixel ratio, and runs only while the new-tab page is the visible page. On a loaded site tab the new-tab document is hidden, so its animation loop makes no calls; measurements in §13.3 show the artwork share there is not measurable.

### 12.9 Exports and local clearing

- **Exports.** `ExportData { kind }` (`ExportKind::{History, Bookmarks, Settings, Permissions, Diagnostics}`) writes one readable file to `$XDG_DATA_HOME/altrum/exports` (`0700`, created with `ensure_private_dir`), named with the Unix timestamp: `history-<stamp>.json` (normal-scope rows: url, title, visitCount, firstVisit, lastVisit — an export in a private window is refused with "history is not saved from a private window, so there is nothing to export"), `bookmarks-<stamp>.html` (the Netscape bookmark format of §10.1.2), `settings-<stamp>.toml` (the canonical TOML of the live config), `permissions-<stamp>.json` (origin, kind, decision, updatedAt) and `diagnostics-<stamp>.json` (the local diagnostic reports, carrying the note "Nothing here was transmitted by Altrum."). Each file is written through the atomic `0600` helper; the settings export contains no cookies, passwords, tokens or private activity, because Altrum stores none of those in config or the database.
- **What clearing never does.** No clear or delete action removes downloaded files, exports, bookmarks in the store, or the database file. Clearing download history leaves finished files and active rows; the history clear keeps bookmarks and downloads; the diagnostics clear iterates only names returned by the validated listing. Deleting local data does not erase copies that may exist elsewhere (remote servers, backups, the exports folder itself), and the dashboard text says so.
- **Retention.** History retention (`retention_days`, pruned at startup and on a settings change) is unchanged from §10.1. Diagnostic files are bounded by the 50-report listing cap. The outbound log is bounded to 200 entries in memory and is never written to disk.

### 12.10 Unicode-aware history and bookmark search

SQLite's built-in `LIKE` folds ASCII only, so Phase 3 registers a scalar SQL function `altrum_fold(text)` (deterministic, UTF-8, `text.to_lowercase()` in Rust) in `inspect_and_prepare` and searches with `altrum_fold(title) LIKE ? ESCAPE '\' OR altrum_fold(url) LIKE ? ESCAPE '\'` (bookmarks also fold folder and tags). `history::query_terms` filters control characters, caps the length of each term, drops duplicates and lowercases with Rust's `to_lowercase()`; `like_pattern` wraps each term as `%term%` escaping `%`, `_` and `\`. `STRAẞE` therefore finds "Straße", `ПРИВЕТ` finds "привет", and Turkish dotted/dotless I and Greek follow Unicode default casing; accent folding, `ß`↔`ss`, stemming and ranking are not done. The cost is that a query with no match can use no index and folds every row on the judge's side of the comparison: measured in §13.3 at ≈42 ms for 50,000 rows against ≈23 ms in Phase 2, linear in table size; queries with matches still stop after `LIMIT` rows in `last_visit` order. `store::tests::history_and_bookmark_search_fold_non_ascii_case` covers the folding.

### 12.11 Palette confirmations and settings organisation

- **Destructive palette entries.** `DESTRUCTIVE_PALETTE_IDS` in `app.js` is `['history.clear', 'downloads.clear_finished', 'settings.reset', 'shortcuts.reset']`. Choosing one arms it (`state.palette.armed`) and a second `Enter` on the same entry runs it; typing in the filter or moving the selection disarms it. `palette_run(id)` in native code revalidates the id as before. `consent.disable_all` is deliberately not in the list — it only switches optional sharing flags off — and runs on the first `Enter`. `palette_items()` is still computed only while the palette overlay is open.
- **Keybindings.** The registry in `src/app/keys.rs` now has 33 actions; `NewPrivateWindow` (id `new_private_window`, category Window, default `Ctrl+Shift+N`) is the addition. It is rebindable and disableable through `[keybindings]` like every other action; conflicts are rejected and rolled back on a failed save as in §10.6.
- **Settings page.** Twelve groups in fixed order: Appearance; Artwork and animations; Search; Browsing behavior; Privacy; Data sharing and diagnostics; Website permissions; Cookies and storage; Content blocking; Downloads; Keyboard shortcuts; Advanced settings. The privacy dashboard at the top summarises consent, blocking, cookie policy, stored permissions, retained data and retention, private-window behaviour, external services, and the export, deletion and "disable all optional data sharing" actions. `patchForSetting` dispatches the `artwork`, `consent`, `privacy`, `permissions` and `blocking` prefixes to typed `SettingsPatch` fields, which native code validates and applies all-or-nothing as in §10.5. The page keeps its scroll position across snapshot re-renders and keeps the terminal look (monospace cell grid, square borders, `[label]` buttons, no native tooltips).

### 12.12 IPC additions and isolation review

`UiCommand` gained, in a privacy/permissions/local-data block: `PermissionDecision { id, decision }`, `RevokePermission { origin, kind }`, `ClearPermissions`, `ClearData { category }`, `DeleteSiteData { site }`, `RefreshSiteData`, `ExportData { kind }`, `GenerateDiagnostic`, `DeleteDiagnostic { name }`, `ClearNetworkLog`, `DisableAllConsent` and `ArtworkRandom`. `DataCategory`, `ExportKind` and `PermissionDecision` are closed enums parsed from their slugs; the message size cap `MAX_IPC_BYTES = 64 KiB` is unchanged.

Review notes:

- no new command carries a filesystem path, a shell string, a URL to execute or a script; `ExportData`, `ClearData` and `PermissionDecision` take enum slugs only;
- `PermissionDecision.id` must be the front of the active tab's prompt queue, and `PendingPermissions::resolve` answers each held WebKit request at most once; the origin and kinds come from the native request registration, not from the UI;
- `RevokePermission` only deletes a matching `(origin, kind)` row; `kind` is checked with `known_permission_kind` before a row can be stored from a prompt; `DeleteDiagnostic.name` passes `valid_diagnostic_name` before a path is formed;
- `DeleteSiteData.site` is reduced to a hostname before WebKit is asked to remove data, and clearing is requested by data-type bitflags chosen in native code, never by path;
- the only new content injected into site WebViews is the fixed GPC/DNT script of §12.7 (constant text, no user input) and the content-blocker JSON built from bundled constants plus normalized hostname exceptions (host-boundary regexes, no disjunction or escape); the site WebViews still have no IPC handler and no custom protocol;
- state reaches the chrome as JSON in the snapshot (`UiState` gained consent/diagnostics/log/blocking/permission/site-data/storage/artwork fields) and is inserted as text nodes; nothing is evaluated as code.

### 12.13 UI notes

- `src/ui/assets/app.js` (≈4.8k lines) and `app.css` (≈2.1k lines) remain framework-free; the CSP is unchanged (no inline styles or scripts, `style-src 'self'`), dynamic styling goes through CSSOM and classes, and values are inserted as text nodes.
- New overlays/state: the `permission` prompt (opaque full-window panel like the others, focus on `[deny]`, restored automatically when a prompt is waiting for the active tab and no other overlay is open), the settings navigation with twelve groups, the consent rows with per-category status text and an on/off switch, the diagnostics / exports / outbound-log panels, the permissions list with per-row revoke, the cookies-and-storage list with two-step per-site delete, the content-blocking panel (preset select, four category checkboxes, exception input, compiled status and note), and the artwork picker with canvas previews.
- Two-step inline confirmation is reused for every destructive action in these panels (clear history, clear finished downloads, clear a data category, delete one site's data, revoke-all, delete a diagnostic, clear diagnostics, reset artwork, reset settings). A permission prompt is not two-step; it is a single explicit choice per request.
- Keyboard handling specific to this phase: the permission prompt's single-answer keyup release (§12.4); the artwork picker's thumbnails never animate, so tabbing through twenty cards costs no frame work; the settings page restores focus and scroll after each snapshot.

### 12.14 Tests

- `cargo test --locked` runs **175 unit tests**: 79 original + 18 Phase 1.2 + 54 Phase 2 + **24 Phase 3**. Phase 3 counts by module: `artwork` 3 (new), `blocking` 7 (new), `consent` 6 (new), `browser` +3, `commands` +1, `store` +4; two existing store tests were updated for schema 2. Test names and what they prove are listed in §13.1.
- `tests/e2e/run.sh` grew from 160 to **250 checks** (+90) and `tests/e2e/server.py` gained `/perm-report` and `/download/medium` fixtures. The new checks live in the `p4` profile (`p4a`: consent, artwork, permission prompt, private window, clear-on-exit; `p4b`: persisted decisions, global block, downloads; `p4c`: concurrent downloads and ownership; `p4d`: orphan recovery at relaunch) and the `p5` profile (in-place schema-v1→v2 migration, default settings).
- `.github/workflows/ci.yml` was not changed for Phase 3 (its `e2e` job already builds release and runs `tests/e2e/run.sh`) and was not run on GitHub.

## 13. Phase 3 verification results

### 13.1 Automated (pinned toolchain 1.100.1, `--locked`)

Run on the final tree (only documentation and `artifacts/` changed after the builds and the clean e2e run; no `src/` file changed afterwards):

- `cargo fmt --all -- --check`: clean (exit 0).
- `cargo clippy --locked --all-targets --all-features -- -D warnings`: clean (exit 0).
- `cargo test --locked --lib`: **175 passed, 0 failed** (79 original + 18 Phase 1.2 + 54 Phase 2 + 24 Phase 3). Counts by module: app 13, artwork 3, blocking 7, bookmarks 7, browser 12, commands 4, config 12, consent 6, downloads 10, find 15, history 7, internal 2, navigation 12, privacy 5, storage 21, store 20, tabs 16, ui 3. The 24 new tests:
  - `store` (4 new, 2 updated): fresh schema 2 with `instances`, `permissions` and `downloads.owner`; in-place v1→v2 migration preserving history, bookmarks and finished downloads, giving the old row an empty owner and sweeping the unowned in-flight row to `interrupted`; download ownership — a live owner's active rows are kept and not pruned while dead-owner rows become `interrupted`; permission rows stored, replaced, deleted and cleared; `bowser_fold` folding non-ASCII case in history and bookmark search (`STRAẞE`, Cyrillic, `İstanbul`, Greek).
  - `consent` (6): every category defaults off and blocks transmission; categories are independent and enabled ones still answer `TransmissionUnavailable`; status text; a report is scrubbed and round-trips locally; diagnostic names reject traversal and odd names; the network log is bounded and stores no query or full URL.
  - `blocking` (7): defaults are active `standard` with valid WebKit JSON; presets validate; `strict` adds the social category; `custom` honours the individual flags; exceptions normalize to hostnames and match subdomains only; rules use host boundaries with no disjunction or escape; status reports limits and counts honestly.
  - `artwork` (3): 20 distinct modes with the four kept ids present; the 16 parameters reject unknown keys and out-of-range values; presets are valid and a random mode is animated and differs from the current one.
  - `browser` (+3): permission labels cover all eight kinds; site names match hosts and subdomains only; the GPC/DNT script is absent unless requested.
  - `commands` (+1): the privacy, permission, export and artwork commands parse, and unknown slugs are rejected.
- `cargo build --locked` and `cargo build --release --locked`: clean. Release binary **4,816,232 bytes** (was 4,242,792 in Phase 2; the increase is the new native modules and UI, the bundled SQLite amalgamation was already present); debug binary **121,746,480 bytes** on the final rebuild (121,712,152 bytes before it; Phase 2: 115,593,688). The release build was a no-op after the last source edit (00:27), and the clean e2e run finished at 00:54 against that binary.
- `cargo +1.92 check --locked --all-targets` with rustc 1.92.0: clean (exit 0, 6.19 s), MSRV 1.92 re-confirmed for the Phase 3 tree.
- `node --check src/ui/assets/app.js`, `sh -n run.sh`, `bash -n tests/e2e/run.sh`: all exit 0 (re-checked after the last edit to the e2e script).
- `.github/workflows/ci.yml` was **not executed on GitHub** — no runner access from this workspace.

### 13.2 End-to-end suite and live checks

**`tests/e2e/run.sh` (250 checks, local fixtures only, real release binary):** **250 passed, 0 failed, exit 0** on an explicit nested Xephyr display (1280×1024, no window manager), total run about 7 minutes. Log kept outside the repository: `/tmp/opencode/live3/e2e_p3_final3.log` (the throw-away profile directory `/tmp/bowser-e2e.0Vpd1C` was kept with it). A debug-binary run also finished 250/0 (`/tmp/opencode/live3/e2e_p3_run3.log`).

The suite's original 59 checks and Phase 2's 101 checks pass unchanged (one Phase 2 helper was replaced: see the harness note below). The 90 new checks:

- **Consent, config and artwork (`p4a`, `p5`; consent/artwork/config/defaults labels):** the profile starts with a custom config (some consent categories on, a custom artwork mode, speed 1.5, a mode parameter); loading does not rewrite the file; each consent switch saves independently; "disable all" leaves no category enabled while unrelated privacy switches survive; the palette's shuffle saves a different animated mode (never `matrix` or `static`), survives a restart and config rewrite, and the mode parameter and speed survive too; the first palette write on a fresh profile stores the defaults.
- **Permission prompt and stored decisions (`p4a`, `p4b`; permissions labels):** a page requests notifications; the prompt opens on `[deny]`; key navigation and a keyboard answer produce exactly one `notify=…` report from the fixture (single answer); "always allow" and "always deny" store `http://127.0.0.1:<port>|<kind>`; a globally blocked category is denied without a prompt; revoke removes the row and the next request prompts again; a decision for one origin does not answer another.
- **Private window (`p4a`; private labels, 17 checks):** `Ctrl+Shift+N` starts a second Bowser process with `--private`; the private window is not in `instances`; the session file still lists only the normal window's tabs; a page that set a cookie in the normal window sees no cookie in the private window (and vice versa); private navigation adds no history row; a private download shows a row marked "not saved to history" and the database has no row for it; closing the private window ends its process and its web processes.
- **Clear on exit (`p4a`/`p4b`, 4 checks):** with `clear_on_exit = true` and a cookie stored, closing the normal window clears WebKit's website data before exit while history, bookmarks, downloads and permission decisions remain.
- **Download ownership and recovery (`p4c`, `p4d`; downloads/recovery labels):** with one instance downloading a slow file, a second instance starts on the same profile and the active row stays `downloading` (owner is the first instance) and is not pruned; the same URL downloaded twice yields two rows and two destination files; three concurrent files complete under distinct names; a live owner's rows survive; after `SIGKILL` of the downloading instance, the next launch marks its orphan `interrupted` with the Phase 2 reason, sweeps the dead instance row, registers itself, and leaves finished rows untouched.
- **Migration and defaults (`p5`; migration/store labels):** a real schema-v1 SQLite database (meta, history, bookmarks, downloads with a finished and an in-flight row) is opened by Bowser: `user_version` becomes 2, the new tables and index exist, `meta.schema_version` is 2, the history row, bookmark and finished download are preserved (owner `''`), the in-flight row becomes `interrupted`; a fresh profile's first palette write stores the default settings including the new `[artwork]`, `[consent]`, `[privacy]`, `[permissions]` and `[content_blocking]` sections.
- **Harness note (test-only fix).** Early release runs exposed a race in the test harness itself: `wait_for 8 test "$(report_count …)" = N` expanded the command substitution once at call time, so a slow fixture report was never re-read. It was replaced by `report_is <line> <count>` (`grep -xc` inside the poll, six call sites). Evidence kept: `e2e_p3_final2_reportflake.log` (248 pass / 2 fail before the fix, both on the stale substitution) and `e2e_p3_final_stuckalt.log` (a run aborted by a stuck Alt modifier in the Xephyr harness, not by Bowser). No product code changed for either.

**Live checks driven with xdotool/xwd probes (debug build, same nested display, throw-away profiles; the 90 e2e checks above are the primary record):**

- **Consent and diagnostics:** switching `usage_stats` on writes it to `config.toml` and the row shows "transmission unavailable"; switching it off shows "disabled" and the saved value is `false`; "disable all optional data sharing" turns all six off. `[generate diagnostic report]` writes `diagnostics/diagnostic-<unix-seconds>.json` (directory `0700`, file `0600`) with no URL, query, path or identifier; the armed delete removes it; the two-step clear empties the folder. The five exports land in `exports/` (`history-*.json`, `bookmarks-*.html`, `settings-*.toml`, `permissions-*.json`, `diagnostics-*.json`); the diagnostics export contains "Nothing here was transmitted by Bowser."; the outbound log listed the session's top-level navigations and submitted searches by origin only, with its "cannot see" notes, and its clear button emptied it.
- **Permission prompt and settings list:** a notification request from the `127.0.0.1` fixture opens the prompt focused on `[deny]`; Tab/Shift+Tab cycle through the four answers; Enter on a keyboard-selected answer produced exactly one `notify=…` report (after the keyup release fix; before it a second report came from the re-activated neighbour button); "always allow" wrote one row for `http://127.0.0.1:<port>|notifications`; the settings page listed it; `[revoke]` removed it and the next request prompted again.
- **Cookies, storage and blocking:** the cookies-and-storage section listed the hosts WebKitGTK reported with their data kinds; the armed per-site delete removed that host's data; `[clear cookies]` emptied the cookie manager. Content blocking showed "39 local rules compiled · preset strict" on `strict`; switching to `custom` and unticking categories moved the compiled count 27 → 21 → 12; an exception host survived a restart through `config.toml` and appeared on the page; the launch log printed WebKitGTK's "hyperlink auditing is deprecated and does nothing" warning once the setting was applied.
- **Artwork picker:** twenty cards with static previews, descriptions and an `[x]` on the selected mode; choosing a card changed and persisted the mode; the larger live preview animated only while the settings page was showing; `[shuffle random mode]` saved a different animated mode (`glitch` in the observed run) and revealed its parameter row; the four presets applied; the two-step reset restored the defaults. Screenshots are kept in the repository under `artifacts/`: `phase3-artwork-picker.png`, `phase3-consent-centre.png`, `phase3-permission-prompt.png`, `phase3-content-blocking.png`.

### 13.3 Measurements (release build, 4-core VM without GPU acceleration)

**Artwork CPU (nested Xephyr 1280×1024, defaults 12 fps / density 1.0 / ten-glyph ramp / accent; fresh profile per mode, window mapped, 3 s settle, then utime+stime of the bowser process plus every descendant over 10 s of wall time, as % of one core):**

| Mode | % of one core |
|---|---|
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

The VM was busy during the run (load average ≈2.9 on 4 cores including the desktop session, Xephyr and the editor), which is why the same `horizon` sample varied between 29.7 % and 38.0 %; treat single figures as ±25 %. Of the total, the chrome `WebKitWebProcess` accounts for 26–39 points (painting the canvas) and the main process for 2–4 points over its baseline. A separate probe on a loaded site tab found the chrome web process idle (0.1–0.5 %): with the new-tab document hidden, artwork added nothing measurable over the page's own web process (10.0–10.2 % with artwork against 9.4 % with it off; restored site tab 10.0 %, fresh load 10.2 %). The Phase 2 renderer measured ≈14.7 % for `horizon` against a 0.99 % baseline on a quieter VM, so absolute numbers are not comparable across days — today's artwork-off baseline alone is 3.1 %. Freezing the animation (`speed = 0.0`, `enabled = false` or `static`) removes the cost.

**Store search with Unicode folding (50,000 history rows and 2,000 bookmarks in a fresh database, 150 runs each, median with p95 in parentheses):**

| Operation | Time |
|---|---|
| History page list `""` limit 500 | 721 µs (1.39 ms) |
| History `rust` limit 8 | 98 µs (195 µs) |
| History `rust ownership` limit 8 | 149 µs |
| History `rust` limit 500 | 2.2 ms (3.7 ms) |
| History no match `zzzqqq` limit 8 (full scan, worst case) | **42.4 ms** (49.4 ms) |
| History non-ASCII no match `ПРИВЕТ` limit 8 | 44.0 ms |
| History two-term no match `cobalt pigments` limit 8 | 46.5 ms |
| History `article 49999` limit 8 (match near the oldest row) | 58.2 ms |
| Bookmarks limit 6: `rust` / no match `zzzqqq` / `ref` | 1.76 ms / 1.74 ms / 2.23 ms |
| All bookmarks (2,000 rows) | 4.4 ms |
| `list_downloads(500)`, empty table | 36 µs |
| `record_visit` (one `synchronous = FULL` commit) | 117 µs (p95 163 µs) |
| Export 2,000 bookmarks to Netscape HTML (311 KB) | 6.8 ms |

The comparable Phase 2 worst case (`zzzqqq`, full scan) was 22.7 ms; the extra time is `bowser_fold` lowercasing every title and URL in Rust for every row. The generated rows and their order differ from the Phase 2 data set (`rust` limit 8 finds its matches among the newest rows here), so only the full-scan figures are a like-for-like comparison; the Phase 2 database was also larger on disk (12.75 MiB against 9.5 MiB here).

### 13.4 Not verified in this environment (Phase 3 additions)

- GitHub-hosted CI runners for either job.
- Any real transmission of consent data: there is no endpoint and none is claimed. Verified instead: nothing is sent, the dashboard says "transmission unavailable", and configuration round-trips.
- The outbound log's completeness: only Bowser-initiated top-level navigations, submitted searches and diagnostic attempts are visible to Bowser; page subresources and WebKitGTK's internal network activity were never observable and are documented as outside the log.
- Content-blocking effectiveness against real third-party hosts: the bundled hostnames cannot match the `127.0.0.1` fixtures, so the checks prove compilation, rule counts, per-view application, exceptions and status text, not that a specific real tracker was blocked; no blocked-request counter exists to cross-check.
- GPC/DNT as HTTP headers (WebKitGTK has no API; only the JavaScript signals were verified in page script); referrer-policy, DNS-over-HTTPS, speculative-loading and automatic-connection controls (no WebKitGTK API, therefore not offered); hyperlink auditing effectiveness (the setting is deprecated and does nothing; only the launch warning was observed); real WebRTC or DNS-prefetch traffic (the toggles were exercised through WebKit's settings API); HTTPS-first against a host whose TLS is broken (the fallback path was not exercised against a live broken-TLS host).
- Clear-on-exit through `SIGTERM` or a crash, and removal of the instance row on those exits: only the normal close path was verified; the next launch sweeps the stale row.
- Clipboard permission handling: WebKitGTK exposes no permission request, so none could be verified or offered.
- A private window's memory being swapped or dumped; the claim is limited to Bowser keeping no history, session, cookie or permission data for it and its processes exiting with the window.
- The Unicode fold outside the unit-test scripts (Latin sharp S, Cyrillic, Turkish dotted/dotless I, Greek): no live e2e check types non-ASCII text into the omnibox. Full-scan search cost beyond 50,000 rows was not measured.
- Wayland, HiDPI as a full layout check, multi-monitor, audio/video, native printing, screen-reader accessibility, a live reduced-motion toggle, a WebKitNetworkProcess crash and `flock`-less filesystems remain unverified as in §9.4 and §11.4.

## 14. Phase 3.1 implementation notes

Phase 3.1 ("ASCII Artwork Overhaul, Privacy Refinement and Repository
Preparation") rebuilt the new-tab artwork subsystem, tightened how permission
decisions are shared between instances and withdrawn on navigation, guarded
the export of a private window's remembered permissions, expanded the curated
blocking lists and prepared the repository for a private Git remote. The
stack, the schema version (still 2), the IPC trust boundary and the on-disk
config compatibility are unchanged.

**Superseded details.** §12.6's host counts (12/12/6/9 hosts, 30/39 rules)
and §12.8's twenty-mode catalogue, sixteen parameters and picker are replaced
by §14.1–§14.4 and §14.6 below. The Phase 3 records themselves are left as
written.

### 14.1 Renderer: one framebuffer, one painter

Phase 3.1 replaced the ad-hoc per-mode field functions with one small
software-rendering pipeline in `src/ui/assets/app.js`:

- **Persistent framebuffer (`artFB`).** Fixed capacity `ART_FB_CAP = 20480`
  cells (at most 200 columns × 64 rows), typed arrays only: `lum`
  (`Float32Array`), `glyph` (`Uint16Array`, a literal glyph), `rampIndex`
  (`Uint8Array`, an index into the glyph ramp) and `tier` (`Int8Array`,
  0–3, the colour tier; negative = blank). A frame resets the used cells and
  writes into the same arrays; nothing is allocated per frame.
- **Grid and pixel aspect.** The canvas is sized in device pixels for the
  display scale and its grid comes from the measured monospace cell
  (`cellW`/`cellH`). The framebuffer exposes `pixAspect = cellW / cellH` so
  projections, rotation and waves correct for cells being about twice as tall
  as wide instead of distorting geometry.
- **Brightness and colour.** `artLum(v, intensity)` maps a linear 0–1 value to
  `v ** (1 / max(0.4, intensity))`, which is then quantised through the
  configured glyph ramp (`artRamp` keeps the ten-character default if fewer
  than two glyphs are configured). `artTierFor` assigns one of four colour
  tiers (thresholds 0.24 / 0.48 / 0.74), shifted one step when intensity is
  ≥ 1.3 or ≤ 0.7; tiers pick the palette's ink, accent, warm and highlight
  colours. The palette follows the theme (and `accent_color` override, see
  §14.4) and is rebuilt only when the theme or size changes.
- **Painter.** A frame is one background fill plus one `fillText` per
  contiguous run of non-blank cells that share a tier — runs are collected
  into a reusable run array, the fill colour is set once per run, and blank
  cells cost nothing. No DOM node is created or touched per frame.
- **Shared drawing helpers and noise.** `artLine`, `artPolyline` and
  `artDisc` write lit runs with optional additive blending; hash-based value
  noise, `fbm2`, `ridged2`, `hash2`, `smoothstep` and `modeParam` are shared
  by the modes that need them.
- **Modes as pure framebuffer functions.** `ART_DRAW` is a table of 26
  functions keyed by mode id, each receiving the framebuffer, the elapsed
  time and the artwork settings and writing cells through the helpers.
  Modes that grow state (falling columns, particles, pipes, fish) keep it in
  `ART_STATES`, keyed by mode and invalidated whenever the parameter/size key
  changes or the animation is reset. `static` is a non-animating test card.
- **When it runs.** The new-tab timer runs only while the new-tab page is
  active, no overlay is open, the settings page is not showing, artwork is
  enabled and the document is visible; `prefers-reduced-motion: reduce`
  follows `artwork.reduced_motion` (`pause` freezes one frame, `slow` runs at
  35 % speed and at most 6 fps, `ignore` animates normally). The frame rate is
  capped at `min(30, fps)`.

### 14.2 The catalog: 26 modes, five categories, per-mode parameters

`src/artwork.rs` now lists **26 modes** in five categories (the category is a
field of `ModeInfo`, the ids and order are in `MODES`):

| Category | Modes |
|---|---|
| 3D forms | `torus`, `tunnel`, `wireframe`, `sphere` |
| Landscapes | `horizon`, `waves`, `terrain`, `rain`, `fire`, `aurora`, `ocean`, `city` |
| Cosmos | `stars`, `hyperspace`, `vortex`, `orbit` |
| Systems | `radar`, `matrix`, `life`, `pipes`, `aquarium` |
| Patterns | `static`, `plasma`, `glitch`, `fractal`, `moire` |

- **Compatibility.** All 20 earlier ids are kept, `static` stays
  parameter-free, and stored parameters remain keyed `<mode>.<param>`. Six
  modes are new: `wireframe` (rotating wireframe solids), `sphere` (lit
  shaded spheres), `ocean` (procedural swell and reflection), `city`
  (procedural skyline at night), `pipes` (growing box-drawing pipes) and
  `aquarium` (swimming glyph fish and bubbles).
- **Parameters.** 25 of the 26 modes carry one or more parameters in
  `ModeInfo.params` (26 parameters in all): `horizon.mist`, `radar.sweep`,
  `stars.twinkle`, `matrix.fall`, `hyperspace.stretch`, `torus.twist`,
  `waves.frequency`, `terrain.roughness`, `vortex.twist`, `rain.slant`,
  `fire.heat`, `plasma.scale`, `life.density`, `glitch.chaos`, `orbit.tilt`,
  `fractal.zoom`, `tunnel.depth`, `aurora.curtain`, `moire.interference`,
  `wireframe.solids` 1–3, `sphere.count` 2–6, `ocean.swell`, `city.height`,
  `pipes.count` 1–6 and `pipes.turns` 0.05–0.55, `aquarium.fish` 3–18.
  Counting parameters use `step = 1`. `validate_param` accepts only a key
  `<mode>.<param>` that exists, and a finite value inside that parameter's
  own bounds.
- **Presets and random.** `PRESETS` is unchanged. `random_mode` never picks
  `static` or the mode it is excluding.
- **Influences.** Documented in `docs/ARTWORK-REFERENCES.md`: 26 rows mapping
  each mode to the technique that shaped it and the reference that inspired
  it, with the licence of each reference and an explicit statement that no
  reference code or artwork assets were copied. Each mode was reworked in
  Phase 3.1 (some kept in concept, many rewritten from scratch).

### 14.3 Picker and live preview

`browser://settings/` → "artwork and animations" (built by `buildArtPicker`
and `buildArtParams` in `app.js`, styled by the `.art-*` rules in
`app.css`; the CSP still forbids inline styles and scripts):

- **Live preview first.** A panel above the grid shows a `live preview`
  badge, the selected mode's name and category, its description and an
  880×300 canvas drawing 92×22 cells. It animates only the selected mode with
  the current settings, theme and parameters, at no more than 12 fps, and
  stops when the settings page is left, the document is hidden, artwork is
  disabled or the mode is paused. The new-tab stage behind is hidden and
  paused while settings are open.
- **Cards.** Each mode is a card with a static thumbnail (480×200 canvas,
  56×15 cells, drawn once and never animated), name, and a one-line
  description, grouped by the five categories.
- **Finding a mode.** Category chips (with "all") plus a search box filter
  the cards by name, id or description; a state line counts the visible cards
  ("N of 26 modes"). Choosing a card applies and saves the mode immediately,
  marks it `[x]` and outlined, and updates the live preview.
- **Per-mode controls.** Below the grid, the selected mode's parameters
  appear as bounded number fields; changing one sends an `update_settings`
  patch for `artwork.params.<key>`. `[reset <label> parameters]` removes
  that mode's stored parameter values (back to defaults) without touching
  other modes.
- **Global controls.** Shuffle (random mode), enable/disable artwork, speed,
  frame rate, density, glyph ramp, intensity, accent tint, accent colour
  override, reduced-motion policy, amplitude, horizon position,
  shuffle-on-launch, the four presets and the two-step reset of everything.
- **Shuffle on launch.** With `shuffle_on_launch = true`, the first state
  message received by the chrome window triggers the existing
  `artwork_random` command once per page load (`state.artShuffleDone`), so
  even a saved `static` placeholder is replaced by an animated mode.

### 14.4 Artwork configuration

`ArtworkConfig` keeps every earlier field and adds three controls, validated
in Rust on load (with warnings, never a rewrite) and on update through the
all-or-nothing `SettingsPatch`:

| Key (TOML) | Meaning | Validation |
|---|---|---|
| `intensity` | brightness / contrast of the luminance mapping and colour tiers | 0.4–1.6, default 1.0 |
| `accent_color` | `#rrggbb` override for the artwork accent; empty = use the theme accent | empty, or `#` + 6 hex digits, normalised to lower case; anything else → warning + default |
| `reduced_motion` | what `prefers-reduced-motion: reduce` does | `pause` (default), `slow`, `ignore` |

Out-of-range, unknown or non-numeric `[artwork.params]` entries are ignored
when loading and dropped from the file on the next save. `src/config/default.toml`
carries the full commented block for all 26 modes and the new keys, and the
`README.md` sample is copied from it.

### 14.5 Privacy refinements: permissions, revocation, embedded frames, export

- **Decisions are re-read, not cached.** `store.get_permission` reads one
  row; `App::refresh_permissions_cache` reloads the stored decisions at the
  top of `on_permission_requested` and of every `handle_command`, so an
  "always allow/deny" revoked — or written — by another instance through the
  same database takes effect on the running instance's next request, without
  a restart.
- **Pending prompts are invalidated.** `invalidate_permission_prompts`
  drops the queued prompts for a tab (and `invalidate_prompts_for_other_origin`
  those for a different origin) and sends `AppEvent::PermissionRejected
  { tab_id, origin, kinds, reason }`, so WebKitGTK receives a deny for a
  request whose prompt is withdrawn. It is called when a new main-frame load
  starts on the tab (`on_load_started`), when the URL changes to another
  origin (`on_url_changed`), when the site process terminates
  (`on_process_terminated`) and when the tab is closed (`close_tab`).
  `on_permission_decision` re-verifies that the tab, origin and pending
  request still match before anything is stored. A withdrawn request grants
  nothing and stores nothing; the next request raises its own prompt, and an
  answer arriving for a stale prompt is rejected. `settle_permission_overlay`
  closes the overlay when the active tab has no prompt left.
- **Embedded frames are refused.** WebKitGTK's `permission-request` signal
  names only the WebView, and a request from an iframe is attributed to the
  top-level page. Before a prompt is shown, `src/browser/controls.rs` runs
  `FRAME_PROBE_SCRIPT` in the committed document through
  `WebView::evaluate_javascript` in an isolated script world
  (`FRAME_PROBE_WORLD`): it counts child frames and frame-like elements
  (`iframe`, `frame`, `object`, `embed`, `fencedframe`) and returns
  `frames=N;nodes=M`. A non-zero count, a probe that cannot run, or an origin
  that changed while the probe was in flight is denied with no prompt and
  nothing stored. This is a deliberate, documented limitation: a page that
  embeds frames cannot obtain these permissions, because Altrum will not ask
  on behalf of an origin it cannot reliably identify.
- **Private permission export needs explicit confirmation.**
  `UiCommand::ExportData` carries `confirm_persistent` (default `false`),
  and `private_permission_export_refusal(private, confirm_persistent, path)`
  refuses an unconfirmed export from a private window with a notice that
  names the exact persistent file it would create. Only the confirmation
  flow in the chrome sends `confirm_persistent: true`; the written payload
  records `"privateWindow": true`. Normal windows are unaffected.

### 14.6 Curated content-blocking lists

The four categories were extended by hand: analytics and trackers 38 hosts,
advertising 41 hosts, vendor telemetry 21 hosts, social widgets 13 hosts plus
5 host-and-path rules (18 rules) — **100 rules** for `standard`, **118** for
`strict`. No third-party or licensed filter list was downloaded, imported or
bundled; there is no update mechanism and no claim of comprehensive
protection. The new unit test `bundled_host_lists_are_clean_substantial_and_not_overlapping`
guards the shape: plain lower-case host names, no duplicates across
categories, no host already covered by a broader rule in its own category,
at least 12 hosts per category.

### 14.7 Repository preparation

- `.gitignore` (80 lines) excludes build output (`target/`, `**/target/`),
  user files under `uploads/` and `recordings/`, local screenshots, test and
  runtime profiles, SQLite databases and journals (`*.db`, `*.db-*`,
  `*.sqlite*`), session files, diagnostics and exports, `.env`/key/credential
  files, editor and agent-local configuration. `artifacts/` is intentionally
  not ignored (curated, checked-in verification images).
- **Licence review finding.** `Cargo.toml` declares `license = "MIT"` and
  `publish = false`, but the repository has no `LICENSE` file. This was
  recorded, not changed: adding a licence file or altering the declared terms
  needs the owner's approval. The third-party references in
  `docs/ARTWORK-REFERENCES.md` are influences only; no third-party code or
  assets are bundled.
- No git repository, remote or GitHub repository exists yet; nothing was
  published.

### 14.8 Tests

- Six new unit tests (181 in total): cross-connection permission revocation
  in the store, the 26-mode catalogue and its parameters, the Phase 3.1
  artwork controls through the config patch/TOML round-trip and warnings,
  bundled list hygiene, and the private-export guard.
- The end-to-end suite gains 68 checks (318 in total), listed under
  [End-to-end checks](MANUAL.md#end-to-end-checks): artwork controls and
  invalid-config repair, shuffle-on-launch, all 26 modes starting in their own
  profile, cross-instance permission revocation, withdrawn prompts and
  embedded-frame denial. Harness fixes: `xdotool type --clearmodifiers`,
  `focus()` raising the target window before clicking (no window manager on
  the nested display), and a `local` declaration split in `art_mode_runs`.

## 15. Phase 3.1 verification results

### 15.1 Automated (`--locked`, toolchain 1.100.1)

Run on the final tree after the last source change (the `clearConfirm()` label refresh in `src/ui/assets/app.js`); only documentation was edited afterwards.

- `cargo fmt --all -- --check`: clean (exit 0).
- `cargo clippy --all-targets --all-features -- -D warnings`: clean (exit 0).
- `cargo test --locked`: **181 passed, 0 failed** — Phase 3's 175 plus 7 new tests, one of which replaces the old 20-mode catalogue test (net +6). Counts by module: app 14, artwork 4, blocking 8, bookmarks 7, browser 12, commands 4, config 14, consent 6, downloads 10, find 15, history 7, internal 2, navigation 12, privacy 5, storage 21, store 21, tabs 16, ui 3. The new tests:
  - `artwork`: `catalog_has_twenty_six_distinct_modes_and_keeps_every_original_id` (the 26-mode catalogue with all 20 original ids kept; replaces the 20-mode catalogue test) and `every_category_has_modes_and_new_modes_validate_their_parameters` (each category non-empty, the new modes' parameter bounds and defaults, parameter rejection);
  - `config`: `artwork_31_controls_default_validate_and_round_trip` and `artwork_31_controls_from_toml_are_validated_with_warnings` (`intensity`, `accent_color` normalisation, `reduced_motion`, per-mode parameters, invalid raw values warned about and repaired on save, never on load);
  - `store`: `permission_revoked_in_one_instance_is_immediately_visible_to_another` (two connections on one database; a delete and an insert from the other are seen at once);
  - `app`: `private_permission_export_is_refused_until_confirmed_and_names_the_file` (the guard refuses without `confirm_persistent`, and its message names the persistent file and the private window);
  - `blocking`: `bundled_host_lists_are_clean_substantial_and_not_overlapping`.
- `cargo build --locked` and `cargo build --release --locked`: clean (debug 13:59, release 14:00, after the label fix).
- `node --check src/ui/assets/app.js`, `sh -n run.sh`, `bash -n tests/e2e/run.sh`: exit 0.
- `cargo +1.92 check` (MSRV) was **not** re-run in this pass; it was clean for the Phase 3 tree.
- `.github/workflows/ci.yml` was **not executed on GitHub** — no runner access or authorisation from this workspace.

### 15.2 End-to-end suite and live checks

**`tests/e2e/run.sh` (318 checks, local fixtures only, release binary):** **318 passed, 0 failed** (59 Phase 1 + 101 Phase 2 + 90 Phase 3 + 68 Phase 3.1) on an explicit nested Xephyr display (1400×1000, no window manager), run against the final release binary (built 14:00, including the `clearConfirm()` fix). The log is kept outside the repository (`/tmp/opencode/e2e_p31_run6.log`); the run took about 8 minutes. The 68 Phase 3.1 checks are listed in the README under "End-to-end checks" (artwork controls and parameters on save, invalid artwork values left on disk until a save and then repaired, shuffle-on-launch, all 26 modes starting in their own profile, cross-instance permission revocation in both directions, unanswered prompts withdrawn by navigation, embedded-frame denial).

- **History flake in an earlier development run.** Run 4 of the same script (release build 13:28, before the label fix) had three history checks fail (visits merging into one row, the expected two rows, no `https://` or internal rows) while the machine was heavily loaded (load average ≈6) and other builds were running. An isolated re-run of the same navigation sequence produced the expected rows (visit count 3, two rows, no `https…` row), and the full suite passed in runs 5 and 6 against two later builds. This is recorded as an environment-sensitive timing flake of that run, not as a pass by assumption; the history code did not change in this milestone.
- **Harness fixes.** `focus()` now raises the target window (`xdotool windowraise`) before clicking: without a window manager every window maps at the same position, so the second instance's window covered the first and pointer clicks aimed at the first landed on the second — the cause of the two-instance check failures. The withdrawn-prompt check now deletes the temporary allow from the database first and asserts the row is gone, so a leftover allow cannot auto-grant the prompt the check means to test.

**Live checks (interactive; xdotool input, X screenshots and pixel probes against the real binary on the nested Xephyr display, throw-away profiles; the e2e checks are the primary record):**

- **Picker and live preview (release build probe).** With the picker open, the static thumbnails did not change between frames 1.1 s apart (standard deviation 0.000) while the live preview canvas did (mean absolute difference standard deviation 5.284; 9.03 % of pixels changed over 1.1 s), and only the selected preview animated. Search and category chips filtered the grid ("oc" → 2 cards, "ocean" → 1 card; the "3D forms" chip showed 4 of 26 modes). Selecting the Ocean card showed "Ocean — Landscapes"; entering 1.5 in its `swell` field wrote `"ocean.swell" = 1.5` to `[artwork.params]`, and `[reset Ocean parameters]` removed it so the default 1.0 was shown and saved again.
- **Every mode in a real window.** All 26 modes were started in a real Bowser window on the nested display, captured at two moments to confirm motion, and inspected one by one; weak first drafts were rewritten (six rework batches plus a sphere-lighting pass). Captures: `artifacts/phase3.1-artwork-contact-sheet.png`, `artifacts/phase3.1-artwork-picker.png`, `artifacts/phase3.1-artwork-live-preview.png`. Frame-to-frame mean absolute differences over 0.6 s confirmed every animated mode moves; `static` showed no change.
- **Window sizes and densities.** Captures at 900×700, 1280×820 (roomy and compact) and a small/compact layout showed the grid adapting to the stage (torus 108×30 cells at 900×700, ocean 153×36 and aquarium 153×38 at 1280×820, city 108×30 at 900×700 compact): `artifacts/phase3.1-artwork-layouts.png`. Nothing was stretched or clipped at those sizes.
- **Private permission export (real private window).** On `browser://settings/` the advanced section stated that the window's permission decisions live only in memory and named the file a confirmed export writes. One click on `[permission decisions]` turned the button into the highlighted `[confirm: write private permission decisions to a persistent file]` and wrote nothing. A second click within the confirmation window wrote `permissions-<timestamp>.json` (mode `0600`, 378 bytes) with `"privateWindow": true`, the private-window note and the session's empty `permissions` list; the status line announced the export and the button returned to its normal label. One further click only re-armed the confirmation; no second file was written. This check also found a small UI-state bug: the button used to keep its amber confirm label after an export because `clearConfirm()` reset the state without refreshing the labels. It now calls `refreshConfirmLabels()`; the flow was re-run against the rebuilt debug binary with the same result, and the release binary's guard is covered by its unit test.

### 15.3 Measurements (release build, 4-core VM without GPU acceleration)

**Artwork CPU (nested Xephyr 1400×1000 with the window at 1280×820; defaults 12 fps / density 1.0 / ten-glyph ramp / accent / intensity 1.0; fresh profile per row, window mapped, 5 s settle, then utime+stime of the bowser process plus every descendant over 10 s of wall time, % of one core):**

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

Eleven of the 25 animated modes were sampled: 22.8–41.4 % of one core, median 31.5 %, against 2.6–2.9 % with artwork off or `static`. The Phase 3 renderer measured 29.3–43.1 % (median 34 %) over nine animated modes on a quieter VM; five modes appear in both samples (`horizon` 29.7 → 33.1 %, `plasma` 33.1 → 32.4 %, `moire` 43.1 → 41.4 %, `fractal` 34.9 → 28.8 %, `matrix` 37.2 → 31.5 %). The rebuild did not materially lower CPU use — two of the five shared modes went up and three went down, and on this software-rendered display the cost is drawing the canvas every frame, as the Phase 3 per-process breakdown showed. The VM was busy (load average 3.5–5.5 on 4 cores, including the desktop session, Xephyr and the editor), so treat single figures as ±25 % and the shared-mode differences as within noise. Not re-measured in this pass: artwork on a loaded site tab or a minimized window, and the effect of `intensity`, `density`, `fps` or the per-mode parameters on CPU beyond what those settings change in the renderer.

### 15.4 Not verified in this environment (Phase 3.1 additions)

- Combined with §13.4, which still applies (Wayland, real HiDPI display, multi-monitor, audio/video, native printing, screen-reader accessibility, a live OS reduced-motion toggle, real third-party tracker blocking, GPC/DNT headers, SIGTERM clear-on-exit, clipboard permission, crash dumps/swap, non-ASCII typing in e2e, hosted CI).
- The embedded-frame permission rule was exercised with a same-origin iframe fixture only. The probe counts any child frame or frame-like element, but cross-origin and dynamically inserted frames were not separately driven. Its consequence — a page that embeds frames cannot obtain these permissions — is intended behaviour.
- Cross-instance permission revocation was driven by deleting and inserting the database row from outside the browser (the same SQL path another instance's revoke uses), not by clicking revoke in the second window.
- The artwork CPU figures cover 11 of the 25 animated modes at default settings; colour contrast and real HiDPI rendering of the artwork were not measured; the picker's behaviour with very long mode lists was not needed at 26 modes.
- The private permission export's interactive check used the debug build (first pass and the rebuilt one after the label fix); the release binary's guard is covered by its unit test, not by a second interactive pass.
- `cargo +1.92 check` and the GitHub Actions workflow were not run in this pass.

### 15.5 Repository and GitHub status

- No git repository was initialised, no commit was created and no GitHub repository was created: the brief allows a private repository only with explicit authorisation, which was not given in this milestone. The working tree and `.gitignore` are prepared for `git init`.
- Licence files were not added or changed: `Cargo.toml` still declares `license = "MIT"` with `publish = false` and no `LICENSE` file exists (§14.7).
- Hygiene review: README, docs, tests and `artifacts/` contain no personal paths outside the documented `/tmp/...` verification logs, no credentials other than the e2e-only `alice:secret` fixture, and only `127.0.0.1` fixture pages in the screenshots. `uploads/` is ignored by `.gitignore`.

## 16. Phase 4 implementation notes

Phase 4 ("Security, Privacy Hardening, Performance and Everyday Reliability") was
a hardening and measurement pass over the existing implementation: no module was
rewritten, no feature was removed, no dependency was added or upgraded, and no
Cargo file changed. The detailed findings live in the dedicated documents
listed in the README; this section records the architecture decisions that
belong in the design record.

### 16.1 Security decisions

**Why the chrome/site boundary is acceptable as built.** The review in
[docs/SECURITY-AUDIT.md](SECURITY-AUDIT.md) confirmed the intended trust
boundary and documented it: the chrome document (`browser://newtab/`) is the
only privileged WebView and is built from three embedded, fixed assets
(`index.html`, `app.css`, `app.js`); the asset server is an allow-list and
rejects raw `..`, `%` and query strings. Chrome responses carry
`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:;
font-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'`.
Site tabs are untrusted WebKit WebViews created from a separate WebKit context;
the navigation policy allows only `http`/`https` URLs with a host, `about:blank`
and `about:srcdoc`, and rejects everything else. Native IPC accepts one closed
command enum (`deny_unknown_fields`, 64 KiB cap), popups are capped (3 per
second per tab), certificate errors are never bypassed (`connect_load_failed_with_tls_errors`
returns false, `https_first` falls back only after a connection failure, not a
certificate failure), downloads sanitise names and never overwrite, and
`open`/`reveal` exist only as user-triggered commands. No new trust boundary
was introduced in Phase 4; the new surface is described below.

**Permission attribution: no reliable API, so no heuristic.** The
authoritative WebKitGTK reference for `WebKitWebView::permission-request`
(2.54) shows the signal carries only `(webView, request)`; request objects for
geolocation, notifications, media capture and clipboard expose no requester
origin. WebKit's own GTK MiniBrowser falls back to
`webkit_web_view_get_uri(webView)` for those kinds — the top-level URL, which
is wrong for a subframe. Only `WebsiteDataAccessPermissionRequest`
(`requesting_domain` / `current_domain`) and `XRPermissionRequest` name an
origin. The decision was therefore to **keep the conservative model rather than
add an unreliable origin heuristic**:

- requests from pages that embed any frame (or frame-like element) are denied
  without a prompt; the check runs in an isolated script world
  (`altrum-permission-probe`) so page script cannot forge its answer, and the
  origin is re-read when the probe returns;
- `WebsiteDataAccessPermissionRequest` (storage access from embedded content)
  is denied explicitly with its own reason; no prompt is offered for it;
- pending work is bounded: `MAX_PENDING_REQUESTS = 16` (oldest pending cleared
  beyond that, in `controls.rs`), `MAX_PROMPTS_PER_TAB = 4` in the request
  queue, and a probe deadline of `PROBE_TIMEOUT = 2000 ms`. The deadline is a
  `glib::timeout_add_local_once` timer paired with an `Rc<Cell<bool>>` settled
  flag, so a stalled page (main thread blocked) cannot hold a request open
  forever and a late probe answer after the deadline is ignored. Requests whose
  probe times out are denied with "the page did not answer the safety check in
  time"; requests whose origin changed while the probe ran are denied with
  "the page changed while the request was being checked"; a request arriving
  when the queue is full is refused immediately with "too many permission
  requests are already waiting for an answer".

This keeps the guarantee that a prompt is only ever shown when the requester is
the top-level document, and the browser stays responsive under flooding or a
frozen page. The residual limitation — no prompt at all for pages with frames
or unrecognised request kinds — is recorded as the one Medium finding of the
audit, with the API evidence.

**No weakening of WebKitGTK.** No WebKit setting barrier was loosened: TLS
errors, site isolation, the web-process sandbox and the `with_incognito` data
contexts for private views are untouched. The audit checked cross-origin
behaviour, popups, download paths, filesystem access, session restore, private
browsing, config/database corruption handling and resource exhaustion against
controlled fixtures; results are in the audit document.

### 16.2 Privacy decisions

- Nothing in Phase 4 transmits or can transmit user data. The six optional data
  categories in the consent centre remain off by default and
  `authorize()` still returns `TransmissionUnavailable` unconditionally: no
  endpoint exists, and the UI says so on every category ("stored locally: yes
  (you enabled it) · transmission unavailable: no endpoint exists"). No
  telemetry, analytics, crash-reporting or advertising identifier exists or was
  added.
- The outbound-request log stays in memory only (`NETWORK_LOG_LIMIT = 200`),
  and the "what this log cannot see" notes stay static text. Diagnostics are
  clamped and capped and never sent.
- Existing opt-outs are preserved: loading a config never rewrites it, so a
  file that already sets `clear_on_exit`, `gpc`, `dnt`, `https_first`,
  `content_blocking` or `[consent]` values keeps them; the new `[artwork]`
  keys default when missing.
- The audit (docs/PRIVACY.md) distinguishes what Altrum controls, what the
  website controls and what WebKitGTK/system controls, and documents the local
  data controls without claiming forensic erasure.

### 16.3 Tracking-protection decision

The bundled lists (`src/blocking.rs`: 38 tracker, 41 ad and 21 telemetry hosts;
13 social hosts and 5 path rules; standard 100 rules, strict 118) are
unchanged in mechanism. Phase 4 researched EasyList and EasyPrivacy and
measured them (2.2 MB / 1.5 MB, 115,858 network block rules before
deduplication) but did **not** bundle or convert them: they are dual-licensed
GPLv3+ / CC BY-SA 3.0+ (attribution "The EasyList authors (https://easylist.to/)"),
the repository has no LICENSE file and the project's licensing is an owner
decision, and converting them correctly needs a parser and validation pipeline
that does not exist yet. WebKit's content-blocker JSON subset (no
alternation, numeric quantifiers, shorthand, look-around; actions limited to
block, block-cookies, css-display-none, ignore-previous-rules, make-https; no
redirect, CSP, removeparam or scriptlets) means a large share of the filters
would be dropped or changed. The Phase 5 design, compatibility notes and the
licence text are in docs/TRACKING-PROTECTION.md; no list is downloaded at
runtime and there is no update mechanism.

### 16.4 Artwork performance architecture

The new-tab renderer remains in the chrome document (`src/ui/assets/app.js`,
section "artwork runtime"); no native code was added. The changes:

- **Paint path.** A per-glyph tile store rasterises each glyph once per colour
  tier and device-pixel size; `paintFrame` copies tile rows into a 32-bit
  `Uint32Array` framebuffer and issues one `putImageData` per frame. Palette,
  brightness ramp and stage geometry are cached; the accent class and the
  status readout are written only when they change; hot loops use
  `artLen2`/`artLen3` (`Math.sqrt` of a sum of squares) instead of
  `Math.hypot`; `torus` hoists its distance function and inlines the ray loop.
- **Presets.** `artwork.performance` is one of `quality`, `balanced` (default),
  `low_power`, `custom`, and `artwork.render_scale` (0.5–1.0) is used by
  `custom`. `artPerfPreset` maps them to `{fpsCap, scale, adaptive}`; effective
  fps is `max(2, min(fpsCap, preset.fpsCap, artwork.fps))`, with `static`,
  `speed <= 0`, `fps <= 1` and reduced-motion `pause` still stopping animation.
- **Backing-store scaling.** When `scale < 1` the canvas backing store is sized
  `round(css × devicePixelRatio × scale)` while its CSS size stays full; CSS
  `image-rendering: pixelated` upscales it, and glyph tiles are rasterised for
  the scaled cell. An offscreen-buffer-plus-`drawImage` approach was tried
  first and measured slower for `torus`, so it was removed.
- **Timing.** `syncArtTimer` schedules the next frame against the end of the
  previous frame's work with a drift-corrected clock (advanced by real elapsed
  time, clamped per tick so a delayed frame never teleports the scene). The
  adaptive controller (`artAdaptiveSample`) tracks an 8-sample moving average
  of frame work against half the frame interval and multiplies the rate by
  0.75, 0.5 or 0.35 (three steps; two for low power), walking back after 60
  calm samples; `quality` and `custom` never adapt.
- **Stopping.** `shouldAnimateArt` returns false and the timer is cleared when
  the document is hidden (unmapped window), the new-tab page is not the active
  tab, an overlay/menu is open, artwork is disabled or the mode is `static`;
  the settings preview has its own `shouldAnimateArtPreview`. Remapping the
  window or returning to the tab resumes from where it was.
- **Config.** Both new keys are validated (`performance` by name,
  `render_scale` 0.5..=1.0 rounded to two decimals), default when missing,
  keep the file untouched when invalid on load (defaults used with a warning),
  and are saved by the atomic settings patch. The artwork status line shows
  the active preset.

Measured results, the A/B method, per-mode tables and the honest verdict
(≈29–30 % less CPU at the default preset; `torus` nearly unchanged in balanced;
low-power 42–69 % at reduced resolution and 6 fps) are in
[docs/PERFORMANCE.md](PERFORMANCE.md). No mode, parameter or preview feature was
removed and no new mode was added.

### 16.5 Dependencies, CI and repository preparation

- `Cargo.toml` and `Cargo.lock` are unchanged. docs/DEPENDENCIES.md inventories
  the direct and transitive dependencies and records a manual RustSec advisory
  scan (1,647 non-withdrawn advisories against 273 locked name/version pairs:
  0 matches; `cargo-audit` is not installed here, and the scan is not a
  substitute for running it in CI). The gtk3-rs "unmaintained" advisories were
  withdrawn upstream in August 2026.
- Altrum links the distro's WebKitGTK 4.1; security fixes for the engine arrive
  through the distribution's package updates, not through Altrum releases. This
  is stated in docs/DEPENDENCIES.md with the versions tested.
- `.github/workflows/ci.yml` gained syntax checks for the e2e shell script and
  fixture server alongside the existing `node --check`; the workflow has still
  never run on a GitHub runner. `.gitignore` gained Python caches. No `LICENSE`
  file was added and the licence question stays with the owner. No git
  repository was created and nothing was pushed or published.
- The README was shortened by moving the full limitations list to
  docs/LIMITATIONS.md and the Phase 1–3.1 verification record to
  docs/VERIFICATION-HISTORY.md, and the artwork sections were updated for the
  Phase 4 renderer and settings.
## 17. Phase 4 verification results

Everything in this section was run on 2026-12-25 in the development VM
described in [PERFORMANCE.md](PERFORMANCE.md#2-environment-and-method) (4 CPU
cores, no GPU acceleration, nested Xephyr `:98` at 1400×1000 without a window
manager; rustc 1.100.1, node v24.22.3, python 3.13.5, WebKitGTK 2.54.5).
Where something was **not** run it says so; nothing below is inferred from a
different check.

### 17.1 Automated checks

| Check | Command | Result |
|---|---|---|
| Formatting | `cargo fmt --all -- --check` | clean (exit 0) |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` | clean after one test-only fix (see below) |
| Unit tests | `cargo test --locked` | **183 passed, 0 failed** (2.05 s) |
| Debug build | `cargo build --locked` | succeeds |
| Release build | `cargo build --release --locked` | succeeds; 4,964,328 bytes, sha256 `71ab9ae3c1082eba27570fa4dc25be7cc6079da1125d194008bf0706b019275b` |
| Embedded JS | `node --check src/ui/assets/app.js` | ok |
| Launcher script | `sh -n run.sh` | ok |
| E2E harness | `bash -n tests/e2e/run.sh` | ok |
| Fixture server | `python3 -m py_compile tests/e2e/server.py` | ok |
| Compatibility script | `bash -n tests/compat/smoke.sh` | ok |

- The first clippy run failed on `clippy::assertions_on_constants` in the new
  unit test `pending_request_and_prompt_queue_limits_are_finite_and_pure`
  (`assert!(MAX_PROMPTS_PER_TAB <= MAX_PENDING_REQUESTS)` and the
  `PROBE_TIMEOUT` range). The assertions were moved into `const { … }` blocks
  so they are still checked, now at compile time; clippy is then clean. No
  lint was allowed or silenced.
- **183 unit tests** by module: `app::keys` 11, `app` 3, `artwork` 4,
  `blocking` 8, `bookmarks` 7, `browser::controls` 4, `browser` 9, `commands`
  4, `config` 15, `consent` 6, `downloads` 10, `find` 15, `history` 7,
  `internal` 2, `navigation` 12, `privacy` 5, `storage` 21, `store` 21,
  `tabs` 16, `ui` 3. Phase 3.1 had 181; the two new tests are
  `pending_request_and_prompt_queue_limits_are_finite_and_pure`
  (`src/browser/controls.rs`) and
  `artwork_performance_presets_validate_warn_and_round_trip`
  (`src/config/mod.rs`).

### 17.2 End-to-end suite (`tests/e2e/run.sh`, local fixtures, release binary)

- **Run 1** (16:36–16:45): 359 passed, **6 failed**, all in the newly added
  Phase 4 checks. Each was diagnosed, not silenced:
  1. `/perm-busy.html` had a 60 ms `setTimeout` between asking and blocking;
     the isolated-world probe answered inside that gap, so a normal prompt
     was shown and no timeout occurred. The fixture now blocks synchronously
     right after `Notification.requestPermission()`. With that, the
     development log showed the 2 s deadline firing, the request denied and
     the probe's late answer (~1.8 s later) ignored.
  2. Four spam expectations assumed Bowser's four-prompt queue cap would be
     reached by eight `Notification.requestPermission()` calls. Debug runs
     showed that **WebKitGTK itself coalesces concurrent notification
     requests from one page**: seven were denied immediately and one prompt
     waited. The checks now assert that verified behaviour (some refused at
     once, exactly one prompt pending, Escape answering it, all eight
     denied, nothing granted, nothing stored). The queue cap stays as a
     unit-tested second line.
  3. The tab-close check expected no report from the closing page; Bowser
     deliberately resolves the pending request as denied when the tab
     closes, so the dying page may report `denied` before it goes away. The
     check now requires "never granted, and any report is a denial".
  (Temporary `eprintln!("DBG …")` instrumentation was used for the
  diagnosis, then reverted from backups; the final tree contains no `DBG`
  lines.)
- **Run 2** (16:53:18–17:02:05, fresh profile kept at
  `/tmp/bowser-e2e.8NNZko`): **362 passed, 0 failed** — 318 checks from the
  Phase 3.1 suite (one "second Escape" check removed as redundant) plus
  **44 Phase 4 checks**, all 44 passing: cross-origin nested frame denied
  without a prompt; frames inserted/removed dynamically; the stalled page
  denied at the probe deadline with the window still responsive; the
  eight-request flood; navigation while a prompt is pending; tab close while
  a prompt is pending followed by a normal prompt in the remaining tab;
  artwork performance config kept through a save, not rewritten on load,
  and invalid values repaired to defaults on the next save.
- **Final binary identical to the tested one.** After run 2 the only source
  change was the test-only `const { assert!(…) }` edit from clippy; the
  release binary rebuilt from the final tree has the same sha256
  (`71ab9ae3…`) as the binary run 2 used, so the suite result applies to the
  delivered binary. The suite was not run a third time.

### 17.3 Manual permission checks (development driver)

Besides the suite, a small driver on the release binary exercised the same
fixtures with timestamps: the flood (7 denied within 6 s, 8th after Escape,
0 granted, nothing stored); the busy page (0 reports at 1–3 s while blocked,
`busy=denied` from 4 s, never granted); and in the debug-instrumented run
the timeout/probe ordering. These confirm the e2e results and are the source
of the "seven denied at once" observation.

### 17.4 Screenshots (`artifacts/`)

All captured on the release binary, display `:98`, from a fresh profile
(profile path `/tmp/opencode/...` visible at the bottom of the settings page
in the captures).

| File | Shows |
|---|---|
| `phase4-settings-overview.png` | top of `browser://settings/` — appearance controls and the artwork picker |
| `phase4-artwork-performance.png` | artwork controls: frame-rate limit 12, **performance preset `balanced`**, **render resolution 1**, density, glyph ramp, brightness |
| `phase4-consent-centre.png` | "data sharing and diagnostics": heading, `[disable all optional data sharing]`, "all optional sharing is off", first categories all `[disabled]` with "who would receive it: No recipient … nothing is collected or transmitted" |
| `phase4-consent-categories.png` | the remaining consent categories and the local diagnostic report buttons |
| `phase4-outbound-log.png` | "outbound network transparency": what the log does and does not cover, 0 recorded entries, in memory only |
| `phase4-permissions-cookies.png` | global permission blocks, stored decisions ("every request asks first and is denied by default"), cookies and storage |
| `phase4-content-blocking.png` | the four list categories (38 / 41 / 21 / 18 local rules), preset "standard", per-site exceptions, downloads top |
| `phase4-newtab-balanced.png` | `horizon` at `balanced`: readout `art horizon · 153×37 · 12 fps · balanced · accent on` |
| `phase4-newtab-low-power.png` | same mode at `low_power`: `art horizon · 153×37 · 6 fps · low-power · buffer 50% · accent on` |
| `phase4-newtab-custom.png` | `ocean` at `custom` with `render_scale = 0.5`: `art ocean · 153×37 · 12 fps · custom · buffer 50% · accent on` |
| `phase4-compat-*.png` (11) | the public-site compatibility captures listed in [COMPATIBILITY.md](COMPATIBILITY.md) |

The window's status line on the new-tab page shows the configured rate
(`art horizon · 12fps · animate…`), which the available width truncates; the
page's own readout line shows the effective values including the preset and
buffer.

### 17.5 Public-site compatibility

See [COMPATIBILITY.md](COMPATIBILITY.md): ten public sites plus an
unresolvable host, driven with `tests/compat/smoke.sh` on the release
binary. In the final run (fresh profile, one tab, 12 s settle time) all
ten sites rendered their own pages — example.com, Wikipedia, MDN, GitHub,
Hacker News, Debian, GNU, DuckDuckGo HTML, W3C and LWN — with the first title
change 279–809 ms after Enter, and `https://nonexistent.invalid/` showed
Bowser's error page ("Error resolving \"nonexistent.invalid\". Name or service
not known."). An earlier run hit one transient failure on www.gnu.org
("Operation was cancelled") while host `curl` to the same host was stalling
21 s+ in the TLS handshake; two retries then loaded it normally. Sample size,
method and caveats are in [COMPATIBILITY.md](COMPATIBILITY.md).

### 17.6 Dependencies

Recorded in [DEPENDENCIES.md](DEPENDENCIES.md): `Cargo.toml`/`Cargo.lock`
unchanged; manual RustSec scan of the 2026-12-25 advisory database (1,647
non-withdrawn advisories against 273 locked name/version pairs) found 0
vulnerability and 0 informational matches; `cargo-audit`/`cargo-deny` were
not installed and the scan is not a substitute for them. The gtk3-rs
unmaintained advisories were withdrawn upstream on 2026-08-14. Security
fixes for the engine arrive through the distribution's WebKitGTK updates.

### 17.7 Not verified in this environment

Hosted CI (never run), `cargo-audit`/`cargo-deny`, real malicious/tracker
pages, DRM/video/WebGL-heavy sites, logins and forms on public sites,
Wayland, HiDPI, multi-monitor, audio/video, printing, screen readers,
clipboard permission prompts, real disk-full, network-process crashes, real
desktop "open containing folder", the native overwrite dialog, SIGTERM
clear-on-exit, crash dumps/swap, multi-hour heap growth, the prompt-queue cap
reached through the UI, separate config-load and history/bookmark search
timings, a live `prefers-reduced-motion` change, and revoking a permission
from a second window's UI (the database-level equivalent is covered by e2e).
The full list with reasons is in
[docs/LIMITATIONS.md](LIMITATIONS.md) and
[docs/ALPHA-READINESS.md](ALPHA-READINESS.md).

### 17.8 Repository and GitHub status

The workspace is **not** a Git repository. No repository was created, nothing
was committed, pushed or uploaded, and no GitHub visibility was changed —
that needs the owner's explicit authorisation. There is no `LICENSE` file
(`Cargo.toml` declares `license = "MIT"`); adding one is the owner's
decision. `.github/workflows/ci.yml` now also checks `bash -n
tests/e2e/run.sh` and compiles the fixture server, but the workflow has
never run on a GitHub-hosted runner. `tests/compat/smoke.sh` is a manual
script and is not part of CI (it needs the public internet and was reviewed
by eye).
## 18. Phase 5 implementation notes

Phase 5 ("security hardening, privacy improvements, Linux distribution and
public-alpha preparation") hardened the permission lifecycle, made privacy
defaults explicit and preset-driven, rebuilt the settings page, optimised
two artwork renderers, and added packaging and the public documentation set.
No existing mode, page or data store was removed. Sections 12.4, 12.5 and
12.7 above were edited in place to describe the current permission and
privacy behaviour; this section records the decisions behind them.

### 18.1 Permission lifecycle: tickets, epochs and a fail-closed cache

- **Kinds.** `PERMISSION_KINDS` is eight named kinds (camera, microphone,
  geolocation, notifications, pointer_lock, device_info, media_keys,
  clipboard). `permission_kinds(request)` maps WebKit request objects to
  those ids: wrapped types by `request.is::<T>()`, `UserMedia` to camera
  and/or microphone, and `WebKitClipboardPermissionRequest` (not wrapped by
  the crate) through `request.type_().name()`. Everything else maps to
  `"other"`, which is not a known kind, so the handler denies it at once
  with the class name in the notice and never stores it.
- **Document epoch.** `DocumentEpoch(Rc<Cell<u64>>)` is a counter per tab,
  stored in `App::document_epochs` and cloned into the permission handler
  when a view is created. `App` bumps it in `on_load_started` (every load
  start, including reloads and same-origin navigations), in
  `on_process_terminated` (web-process crash) and in `close_tab` (which
  then removes the entry). The handler captures `document = epoch.current()`
  when a request arrives; the probe and the event carry that number.
- **Ticket check.** `PermissionTicket { id, tab_id, document, origin }` and
  `ticket_is_current(&ticket, tab_exists, current_document, current_origin)`
  live in `src/browser/controls.rs`. `App::on_permission_requested`
  builds the ticket from the event and drops it unless the tab exists, its
  epoch is still `document`, and the tab's committed URL still has the
  same origin. `on_permission_decision` repeats the check before calling
  `allow()`; because both run on the main loop, a navigation that was
  already processed cannot slip between the check and the grant. A
  mismatch resolves the WebKit request with deny, stores nothing and shows
  no prompt.
- **Frame probe.** Before a request becomes an event, the handler evaluates
  `FRAME_PROBE_SCRIPT` in the isolated world `altrum-permission-probe`
  and accepts the request only if the result equals `FRAME_PROBE_CLEAN`
  (`frames=0;nodes=0`). The probe is raced against `PROBE_TIMEOUT` (2 s);
  timeout, script error, a non-clean result, a changed epoch or a changed
  origin all deny the request. Cross-site storage-access requests are
  denied outright, naming the requesting and current domains.
- **Verification of stored decisions.** `App::permissions_verified` and
  `refresh_permissions_cache()` re-read the `permissions` table before
  each request is decided (a single indexed query on the profile database);
  `apply_permission_refresh(cache, verified, result)` is the pure state
  transition used by the unit test, and `stored_decision(cache, verified,
  origin, kind)` returns "no stored decision" whenever verification is
  false. A read error logs "could not verify stored permission decisions…
  stored grants are not honoured until the database can be read again"
  once per verified→unverified transition; the next successful read
  restores normal behaviour. Private windows start verified with an empty
  cache (they have no store); a normal window whose store is missing does
  the same. A failed *write* of an "always" decision leaves the cache
  untouched, applies to that request only, and reports
  "… for this request only: the lasting decision could not be saved (…)".
- **Where it lives.** `src/browser/controls.rs` (`permission_kinds`,
  `request_class_name`, frame probe, `DocumentEpoch`, `PermissionTicket`,
  `ticket_is_current`, `install_permission_handler`), `src/app/mod.rs`
  (`permissions_verified`, `document_epochs`, the two helpers,
  `refresh_permissions_cache`, `on_permission_requested`,
  `on_permission_decision`, epoch bumps), `src/app/events.rs`
  (`PermissionRequested { document }`), `src/ui/mod.rs`
  (`UiPermissionPrompt { document }`).
- **What did not change.** Prompt buttons, default focus on [deny], the
  single-answer keyboard handling, the prompt queue limits
  (`MAX_PENDING_REQUESTS` 16, `MAX_PROMPTS_PER_TAB` 4), revocation being
  future-only, and the rule that private windows never write stored
  decisions.

### 18.2 Privacy presets and new defaults

- **Structure.** `PrivacyConfig` gained `preset: String`, validated
  against `PRIVACY_PRESETS = ["standard", "strict", "maximum", "custom"]`.
  `apply_preset(preset) -> bool` sets `self.preset` and then the fields:
  Standard sets `cookie_policy = "block_third_party"`, `itp = true`,
  `clear_on_exit = false`, `gpc = true`, `dnt = false`, `webrtc = true`,
  `dns_prefetch = false`, `hyperlink_auditing = false`,
  `https_first = true`; Strict is Standard plus `clear_on_exit = true`,
  `dnt = true`, `webrtc = false`; Maximum is Strict plus
  `cookie_policy = "block_all"`; `custom` only relabels. Presets never
  touch `[content_blocking]`, `[permissions]` or any other section.
- **Patch semantics.** `PrivacyPatch` gained `preset: Option<String>`
  (validated in `apply_patch`; unknown names are rejected with "unknown
  privacy preset …; expected standard, strict, maximum or custom"). The
  preset is applied first; then any explicit privacy field in the same
  patch is applied and forces `preset = "custom"`, so "set strict, then
  turn clear-on-exit off" ends as `custom` in one save.
- **TOML.** `to_toml` writes `preset = "…"` first in `[privacy]`.
  `RawPrivacy.preset` is optional: a valid name is kept; an unknown name
  warns and keeps the existing label (the values load as they are); a file
  with no `preset` key but at least one explicit privacy key is labelled
  `custom` without touching any value; a file with no privacy keys at all
  gets the Standard defaults. Loading never writes the file, so an older
  `config.toml` keeps its explicit values and is merely labelled `custom`.
- **HTTPS-first scope.** `navigation::https_first_applies(url) -> bool`
  returns false for loopback, RFC 1918, link-local, unspecified, broadcast,
  multicast, 0/8, 100.64/10, 240/4 IPv4 literals, IPv6 loopback /
  unspecified / multicast / unique-local / link-local and IPv4-mapped
  private addresses, single-label hostnames and names ending in
  `.localhost`, `.local`, `.localdomain`, `.internal`, `.home.arpa`,
  `.lan` or `.home`; `App` consults it before the https rewrite.
- **Palette.** `privacy.preset.standard`, `privacy.preset.strict` and
  `privacy.preset.maximum` (category "Privacy") call `update_settings` with
  `PrivacyPatch { preset }`; the current preset is marked "(current)".
- **Settings UI data.** The settings snapshot's privacy rows now include a
  `privacy.preset` select and expanded help strings; the JavaScript only
  renders the snapshot's labels and help text (see §18.3).

### 18.3 Settings page rebuild

- **Layout.** `buildSettingsPage` in `src/ui/assets/app.js` now renders
  `.set-layout` with two children: `nav#set-nav` (one `.set-nav-item`
  button per entry in `SETTINGS_CATEGORIES`: General, Appearance, ASCII
  artwork, Performance, Privacy, Tracking protection, Website permissions,
  Data management, Downloads, Keyboard shortcuts, Advanced, About) and
  `.set-content#set-content`. Each privacy/group section is wrapped in
  `section.set-group` with an id `set-group-<slug>`; keybindings and
  advanced settings have their own ids. Clicking a nav item sets
  `aria-current="true"`, scrolls the target into view and focuses it.
  "About" is not a group on this page: it opens the internal `browser://about/`
  page through `open_internal`.
- **Search.** A labelled search input (`#settings-search`, with
  `#settings-search-count[role=status]`) filters `.set-row` elements,
  `.dash-section` blocks and groups with no remaining rows, by their
  visible text; the count reports the number of visible rows and says when
  nothing matches; Escape clears the field. The filter is re-applied after
  `renderSettingsPage` re-renders.
- **Help text.** Each privacy switch row carries `row.help`
  (`<details class="set-help"><summary>what does this change?</summary>…`);
  the text comes from the Rust settings snapshot, so it changes with the
  code. `.set-help` spans both grid columns and has a visible focus outline.
- **Balanced label.** The artwork performance preset description now says:
  quality = full resolution and detail at the configured frame rate, no
  adaptive changes; balanced = same resolution and look, lowers the frame
  rate in steps when frames run late; low-power = 6 fps at half resolution;
  custom = your frame rate and render resolution, no adaptive changes.
- **Responsive.** Below 900 px wide the layout collapses to one column with
  the nav above the content.
- **Checked how.** `node --check`, the e2e settings/palette checks, and
  screenshots taken with the final binary (see
  `artifacts/phase5-*.png`); no screen-reader run.

### 18.4 Artwork: Torus and Aurora

- **Torus.** The ray marcher previously stepped up to 64 samples for every
  cell. The torus is centred on the origin, so every point of it (and every
  sample that counts as a hit, within 0.008 of the surface) lies inside the
  sphere of radius `R + r`. A ray that starts outside that sphere must
  pass through it to hit; the per-cell code now computes the ray's closest
  approach and exit distance to a slightly larger sphere (`boundR = R + r +
  0.06`) analytically, skips cells whose ray misses or exits before the
  first sample, and stops the march once the distance travelled passes the
  exit point. Cells that can hit evaluate the identical loop with identical
  arithmetic.
- **Aurora.** Each of the three curtains' base position, hem and height
  depend only on x (or nothing), the horizontal half-width and bend terms
  are row-only, and the streak phase splits into a row part and an x part.
  Those parts are now evaluated once per frame, row or column into small
  `Float64Array`s; the per-cell loop keeps only the terms that mix x and y.
  The expressions and their evaluation order per cell are unchanged.
- **Equivalence evidence.** A harness stubbed the framebuffer (glyph,
  ramp index, luminance, tier) and ran the old and new `ART_DRAW` bodies
  from both `app.js` revisions at four grid sizes, seven timestamps and
  non-default parameters, comparing SHA-256 digests of the full
  framebuffer: identical for Torus (`fa434b8c55aad6f2`) and Aurora
  (`902275969900c7e7`). Timings and the in-app A/B are in
  [PERFORMANCE.md](PERFORMANCE.md) §8.
- **What stayed.** The mode catalogue (26 modes, 25 animated), parameters,
  presets, picker, preview, balanced frame-rate adaptation, pause-when-
  hidden, and the low-power half-resolution path.

### 18.5 Packaging, repository and CI

- `tools/build-package.sh` (bash, no root) assembles the Debian package
  with `dpkg-deb --root-owner-group -Zxz` and the portable tarball with
  sorted entries and `SOURCE_DATE_EPOCH`, writes `SHA256SUMS` (both
  archives) and `build-metadata.txt` (tool versions, binary and lock hashes,
  source-tree hash). `umask 022` keeps file modes stable. Icons come from
  `packaging/make_icons.py` (Pillow, run once; outputs committed).
- `packaging/altrum.desktop` runs `Exec=altrum` (Altrum takes no URL
  argument, only `--private`), with `StartupWMClass=Altrum`,
  `Categories=Network;WebBrowser;`.
- `packaging/copyright` is a Debian copyright-format 1.0 file whose
  `License:` paragraphs say `UNRESOLVED` until the owner adds a licence.
- `.github/workflows/ci.yml` gained a `package` job (build, package,
  checksum check, `dpkg-deb --info/--contents`, `ldd` check, artifact
  upload) and an `audit` job (`cargo-install cargo-audit --locked` then
  `cargo audit`). None of the workflow has run on a hosted runner.
- `.gitignore` gained `/dist/`, agent tool directories and cloud
  credential directories. See [REPOSITORY.md](REPOSITORY.md) for the
  initial-commit plan and the owner decisions still open.


## 19. Phase 5 verification results

Everything in this section was run on 2026-12-25 on the final
`0.1.0-alpha.1` binary (4,995,816 bytes, sha256 `2b2597d2…`) unless a
reference build is named. The full record, including what ran on which
build and what was not verified, is the Phase 5 section of
[VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md); measurements are in
[PERFORMANCE.md](PERFORMANCE.md) §8, security findings in
[SECURITY-AUDIT.md](SECURITY-AUDIT.md) §8, public-site results in
[COMPATIBILITY.md](COMPATIBILITY.md) §5, and the release assessment in
[ALPHA-READINESS.md](ALPHA-READINESS.md) §5.

### 19.1 Automated checks

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | exit 0, no warnings |
| `cargo test --locked` | 189 passed, 0 failed (Phase 4: 183) |
| `cargo build --locked` / `--release` | both succeed; binary sha256 `2b2597d2…`, unchanged |
| `node --check src/ui/assets/app.js`, `bash -n` on `run.sh` and the test/tool scripts, `py_compile` on the Python tools | clean |
| `desktop-file-validate packaging/bowser.desktop` | clean |
| `tools/build-package.sh` and `sha256sum -c dist/SHA256SUMS` | package built; sums verify |
| `dpkg-deb --info` / `--contents`, `tar -tzf`, run of the extracted binary | OK (not an apt/dpkg install) |
| Secret pattern scan (65 text files) | 2 hits, both synthetic test fixtures |
| Relative links in `README.md` and `docs/*.md` | 0 broken |
| `cargo audit` / hosted CI | not run (tool not installed; no repository) |

### 19.2 End-to-end suite and security regressions

`tests/e2e/run.sh` on the final binary: **393 passed, 0 failed**
(`E2E-EXIT=0`, local fixtures, Xephyr `:98`). Of these, 32 are new and one
Phase 4 check was replaced: 27 `p5:` checks drive the permission lifecycle
(same-origin replacement and immediate reload while a request is pending, a
fresh request after reload, navigating away with a prompt open, a locked
database defeating a cached allow, and recovery to a prompt after unlock —
each asserting that nothing stale is stored), and 5 cover the Standard
defaults and palette presets. Unit tests cover the cache fail-closed path,
ticket binding, unknown-kind denial, clipboard mapping and a failed lasting
write. Two things were not driven end to end and are recorded as such: the
clipboard prompt through the page UI, and a real second window revoking a
permission while the first has a prompt open.

### 19.3 Artwork equivalence and CPU

The Torus and Aurora changes (§18.4) leave the 26 modes and their output
unchanged: framebuffer digests from the Node harness are identical for
Torus, Aurora and the untouched horizon control. Node renderer time per
200×100 frame fell from 18.821 to 15.434 ms for Torus (−18.0 %) and from
22.432 to 7.409 ms for Aurora (−67.0 %). In the browser (interleaved A/B of
two artwork-only reference binaries, 12 fps, fixed-quality preset, Xephyr
`:97`, host load 3.1–3.9 from other processes):

- **Torus: −23.1 % median** (37.24 → 28.62 % of one core over 3 pairs; all
  three paired differences negative). The horizon control was flat.
- **Aurora: not measurable** (8 pairs over two trials, mean +0.19 point,
  range −5.25 to +4.91). WebKit's fixed page-paint cost dominates.

Both optimisations are kept because they are bit-exact and strictly less
script work; no browser-level CPU claim is made for Aurora. The adaptive
`balanced` preset and the low-power preset were not re-measured on the
final binary.

### 19.4 Memory

Corrected run of `tools/memory_bench.py` on the final binary
(`artifacts/phase5-memory.json`, 2026-12-25T22:08:21Z, 120 s soak, Xephyr
`:97`, local pages, 3 s settle, processes matched by profile marker): empty
window 292.1 MB PSS / 548.7 MB RSS / 4 processes; one site tab 307.6 MB
PSS; five tabs 539.4 MB PSS (8 processes); ten tabs 800.1 MB PSS
(13 processes); tab churn leaves PSS unchanged; back to empty 307.4 MB PSS
with 4 processes; soak flat (602.0 → 594.8 MB PSS); a second normal
instance adds 207.6 MB PSS; a private window next to the five-tab window
adds 174.5 MB PSS, and a standalone private window is 301.8 MB PSS. Each
extra loaded site tab is a WebKit web process costing about 52 MB PSS with
these small pages. The Bowser process stays at 90–97 MB PSS regardless of
tab count, so most memory is WebKitGTK. No swap in any scenario. The first
run of the harness was discarded after two harness faults were found
(prompt fixtures stealing keyboard focus; a wrong `Ctrl+N` assumption); the
fixed harness is what produced the stored data. These are small local
pages; real sites will use more, and the soak is two minutes, not hours.

### 19.5 Public-site compatibility

`tests/compat/smoke.sh` on the final binary: all ten sites rendered
(layout, text, images, styling verified frame by frame) and the invalid
host showed its error state. Enter-to-first-title-change was 274–335 ms
for nine sites and 1662 ms for DuckDuckGo; GNU was still finishing
subresources when its frame was captured. No failure, no retry.
Interactions (clicks, forms, logins, uploads, downloads, consent choices,
video/DRM, audio, Canvas/WebGL-heavy pages, SPAs) were not exercised on
public sites. Four frames are kept: `artifacts/phase5-compat-*.png`.

### 19.6 Packaging, repository and documents

- `dist/bowser_0.1.0-alpha.1_amd64.deb`: 1,828,860 bytes, sha256
  `48783856142714f9edd19f3e085c4077f048d3de7193ca6602fb333e477cc345`.
- `dist/bowser-0.1.0-alpha.1-linux-x86_64.tar.gz`: 2,233,378 bytes, sha256
  `643d54535b714c701842229ab4b1e333dca6cc20846ce37fd1b81522d854c546`.
- `dist/SHA256SUMS` verifies; `dist/build-metadata.txt` records the binary
  and lockfile hashes, `SOURCE_DATE_EPOCH 1798234899` (built
  2026-12-25T21:41:39Z) and the packaged source-tree hash `cf002992…`.
- The binary extracted from the `.deb` ran on Xephyr `:97` with a fresh
  profile (new-tab rendered; `config.toml` 0600 with the Standard preset;
  `bowser.db` 0600). No `apt`/`dpkg` installation was performed.
- The workspace is still not a Git repository; no commit, remote or push
  was made. Nothing under `src/`, `tests/` or `packaging/` changed after
  the final build; only `tools/memory_bench.py` and documents changed after
  packaging, so the packaged source-tree hash is not the final docs tree.
- The working tree that a first commit would contain is 105 files, about
  9.8 MiB (see [REPOSITORY.md](REPOSITORY.md)).

### 19.7 Screenshots

Five new 1400×1000 frames from the final binary were added:
`phase5-newtab.png`, `phase5-settings-privacy.png`,
`phase5-settings-search.png` (filtering by `webrtc`, "2 of 46 settings"),
`phase5-settings-tracking.png` and `phase5-settings-help.png`. The four
settings frames are the four shown in the README; all were viewed before
being kept.

### 19.8 Not verified

Real installation/removal on Mint, Ubuntu or Debian; desktop-menu launch;
Wayland, HiDPI, multi-monitor, audio/video/DRM playback, printing;
public-site interactions and JavaScript-heavy sites; screen-reader use;
hosted CI; `cargo-audit`/`cargo-deny`; package signing; a third-party
security review; hours-long memory growth; real-site memory; an in-app
Aurora CPU saving; Torus under the adaptive preset on the final binary.


## 20. Phase 5.1 changes and verification (final candidate)

Phase 5.1 kept the architecture of §18 and changed four areas in place. The
complete check record is §6 of [VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md);
this section is the implementation summary.

### 20.1 One version, converted for Debian

- `Cargo.toml` remains the only place the application version is written:
  `0.1.0-alpha.1`. The proposed git tag is `v0.1.0-alpha.1`.
- `tools/debian-version.sh` converts it to the Debian form
  `0.1.0~alpha.1` (`-alpha.N` → `~alpha.N`, `-beta.N` → `~beta.N`,
  `-rc.N` → `~rc.N`, a plain hyphen pre-release → `~`; anything it does
  not understand is an error). It has a `--self-test` that checks the
  ordering with `dpkg --compare-versions`:
  `0.1.0~alpha.1 < 0.1.0~alpha.2 < 0.1.0~beta.1 < 0.1.0~rc.1 < 0.1.0`.
- `tools/build-package.sh` calls it for the control-file `Version`, the
  `.deb` filename and `build-metadata.txt`; the tarball keeps the
  upstream spelling. Earlier Phase 5 packages used a hyphen in the Debian
  version, which dpkg sorts differently from what the project intended;
  those files were removed from `dist/`.
- `packaging/copyright` and `docs/INSTALL.md` use `~alpha.1`; the CI
  `package` job checks the filename, the control field and the ordering.

### 20.2 Privacy controls match what WebKitGTK actually does

- With the installed WebKitGTK 2.54.5, `enable_hyperlink_auditing` is
  deprecated and does nothing (auditing is always on), and
  `enable-dns-prefetching` is a deprecated no-op whose getter always
  returns false. Both were removed as switches from `PrivacyConfig`, the
  settings UI, the preset tables and the documentation. The settings page
  shows a short read-only "engine limits" note instead.
- Old `config.toml` files that still contain `hyperlink_auditing` or
  `dns_prefetching` load without error: the unknown keys are ignored with a
  warning and disappear on the next save; no migration rewrites the file on
  load.
- No script-level workaround for `<a ping>` was added; that residual risk
  and the verified ping request are recorded in
  [LIMITATIONS.md](LIMITATIONS.md) and [PRIVACY.md](PRIVACY.md).

### 20.3 Presets are derived from effective values

- `PrivacyConfig` named presets are a single table (`PrivacyPresetValues`)
  used both by `apply_preset` and by load-time reconciliation. A named
  preset survives loading only if every effective value matches the
  preset's table; any contradicting value makes it `custom` while the
  values themselves are preserved. An explicit `custom` stays `custom`.
  `matching_named_preset()` answers which named preset (if any) the
  current values match; the UI and the command palette use it.
- Changing any individual privacy setting through a patch sets the preset
  to `custom`. A partial config with only a preset name fills the other
  fields with defaults and then reconciles; an invalid preset name falls
  back to `custom` with a warning. Loading never rewrites `config.toml`.
- `BlockingConfig` follows the same policy: a named blocking preset
  (`standard` / `strict`) is authoritative, and individual category flags
  written next to it that disagree are ignored with a warning and
  normalised in memory (not written back). `apply_preset` sets every flag.
  Any individual flag change through a patch makes the blocking preset
  `custom`.

### 20.4 Clear-on-exit coordinates across instances

- `storage::ExitCoordinator` (in `src/storage/mod.rs`) serialises closing
  normal windows on one data directory. Each normal instance holds a shared
  `flock` on `$XDG_DATA_HOME/bowser/exit-lock`; a closing window takes the
  exclusive `exit-close.gate` for the decision, releases its shared lock
  and tries to take the lock exclusively without blocking.
  - if that succeeds, it is the **last** normal window: it clears site
    data if its own config says `clear_on_exit`, or if a pending marker
    exists;
  - if it fails, another normal window is still open: if this window's
    config says `clear_on_exit`, it writes the pending marker
    (`exit-close.pending`) before exiting and clears nothing.
- A window that is about to clear writes the marker first, keeps its window
  open if WebKit reports that clearing failed, re-acquires its shared lock
  and shows the failure; the marker is removed only after a successful
  clear. A missing site-data directory, or a failure to coordinate or write
  the marker, keeps the closing window open when its own setting or a
  pending marker would otherwise require a clear.
- Private windows never take part in this protocol. If coordination cannot
  be set up at all, closing is refused only for a window that would have
  to clear; otherwise closing proceeds.
- The settings summary and manual now say "last normal window only".

### 20.5 Interface labels

Readable labels replaced internal identifiers in settings rows ("Block
third-party cookies", "Block all cookies", "Low power", "HTTPS-first
navigation", and so on) while the config keys and internal IDs are
unchanged. The settings sidebar is 25 characters wide so "Tracking
protection" and "Website permissions" are no longer truncated at 1024×768;
the storage summary uses readable cookie-policy names and mentions the
last-normal-window rule. Screenshots at 1024×768, 1280×720, 1366×768 and
1920×1080 are in `artifacts/phase5.1-*.png`.

