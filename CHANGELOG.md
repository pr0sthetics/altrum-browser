# Changelog

All notable changes to Altrum Browser. Versions follow semantic versioning; this
project is in alpha and its data formats and features may change between
releases.

## Unreleased

- Renamed Bowser to Altrum Browser. Run `altrum` for new and existing profiles.
  Existing Bowser profiles stay in their original directories.

## [0.1.0-alpha.1] — 2026-12-25

First packaged alpha: the Phase 1–4 browser plus the Phase 5 security,
privacy and distribution work. Not an anonymity or hardened browser; see
`docs/ALPHA-RELEASE-NOTES.md` and `docs/LIMITATIONS.md`.

### Security

- Stored permission decisions now **fail closed**: if the profile database
  cannot be read (locked or unavailable), stored grants are not honoured,
  the request is denied with an explanation, and the cache is rebuilt from
  the database once it is readable again.
- Every permission request is bound to one tab, one `DocumentEpoch` and one
  origin. A navigation, reload, same-origin navigation, tab close or process
  termination invalidates the request before it can be shown or granted, and
  an answer is re-checked against the same ticket before `allow()` is called.
- Unknown WebKit permission request classes are denied immediately and can
  never become stored grants. Clipboard requests are their own "clipboard"
  kind; requests from pages with embedded frames are denied because
  WebKitGTK does not expose frame attribution for most request types.
- A lasting permission decision that cannot be saved is reported as
  applying to that request only; nothing is granted from memory alone.
- New regression tests cover ticket binding, concurrent instances, revocations,
  store read failures and recovery, all in unit and end-to-end tests.

### Privacy

- New **privacy presets**: Standard (default), Strict, Maximum and Custom,
  selectable in Settings → Privacy and from the command palette. Presets
  only touch the privacy switches, never content blocking or permissions,
  and any individual change makes the configuration `custom`.
- New-profile defaults: third-party cookies blocked, ITP on, GPC on, DNT
  off, HTTPS-first on, WebRTC on. Existing `config.toml` files keep their
  explicit values and are labelled `custom`; a load never rewrites the file.
- The DNS-prefetch and hyperlink-auditing switches were **removed**: the
  matching WebKitGTK settings are deprecated no-ops (DNS prefetching since
  2.48; hyperlink auditing since 2.50, auditing always enabled). A real
  click on a `<a ping>` link still sent its `POST` with the old switch set
  to `false`. Old keys load with a warning, are ignored, and are dropped on
  the next save; Settings → Privacy shows a read-only engine-limits note.
- A named privacy preset is kept only while every effective value matches
  it; any contradiction is labelled `custom` with a warning, the values and
  the file are left untouched, and an explicit `custom` stays `custom`. The
  same single table drives presets, loading and `[content_blocking]`
  preset normalisation (a named blocking preset decides its category flags).
- HTTPS-first skips loopback, private, link-local, CGNAT, multicast and
  single-label local hostnames so local and LAN addresses are not upgraded.
- Public privacy policy added (`docs/PRIVACY-POLICY.md`), written for
  users and explicit about what leaves the machine.

### Interface

- Settings page rebuilt as a two-column layout: category sidebar (General,
  Appearance, ASCII artwork, Performance, Privacy, Tracking protection,
  Website permissions, Data management, Downloads, Keyboard shortcuts,
  Advanced, About) and a content column.
- Settings search filters rows and groups as you type, reports the number of
  matches, and clears with Escape.
- Every privacy switch has an expandable "what does this change?"
  explanation.
- The "balanced" artwork performance preset is described accurately: full
  resolution and the same look, lowering the frame rate in steps when
  frames run late.

### Reliability

- Clear-on-exit now clears only when the **last normal window** using the
  profile closes. Normal instances hold a shared `flock`; closing windows
  are serialised by a gate and leave a `clear-on-exit.pending` marker for
  the last one, so closing one window never wipes cookies or storage another
  window is still using. A failed engine clear keeps the window open with a
  notice, re-joins the normal-instance set and leaves the marker for retry;
  a close that cannot write or check the marker also stays open. Private
  windows never participate.
- Debian packages now derive their version from the single Cargo version:
  `0.1.0-alpha.1` becomes `0.1.0~alpha.1`, which sorts before
  `0.1.0~alpha.2`, `0.1.0~beta.1`, `0.1.0~rc.1` and the final `0.1.0`.
  `tools/debian-version.sh --self-test` proves the conversion and ordering;
  package filenames, control metadata, `SHA256SUMS` and build metadata all
  use the converted version.

### Performance

- Aurora artwork mode no longer repeats per-row and per-column noise
  calculations for every character cell; Torus stops marching a ray once it
  leaves the torus bounding sphere. Both changes are bit-for-bit identical
  in output (verified by a frame-buffer comparison harness). Measurements
  are in `docs/PERFORMANCE.md`.
- `tools/memory_bench.py` added: RSS, PSS, USS, swap and process counts by
  process group for Bowser and the WebKitGTK helpers across twelve
  scenarios.

### Distribution

- Version is now `0.1.0-alpha.1` in `Cargo.toml`, `Cargo.lock`, the About
  page and the packages.
- Packaging script (`tools/build-package.sh`) builds a Debian package
  (`bowser_0.1.0~alpha.1_amd64.deb`), a portable
  `bowser-0.1.0-alpha.1-linux-x86_64.tar.gz`, `SHA256SUMS` and
  `build-metadata.txt` (with the Debian version, revision, toolchain, and
  scoped input hashes instead of a stale single source-tree hash). The desktop entry, generated icons and a copyright
  file that states the licence is unresolved are included.
- Installation, uninstallation and data-directory documentation
  (`docs/INSTALL.md`), platform support notes (`docs/PLATFORMS.md`) and
  release notes (`docs/ALPHA-RELEASE-NOTES.md`).
- `SECURITY.md`, `CONTRIBUTING.md`; the README is now a short overview and
  the previous long README is kept as `docs/MANUAL.md`.
- CI workflow extended with packaging, checksum and dependency-audit steps
  (not yet executed on a hosted runner).

### Tooling, documentation and verification (Phase 5.1)

- `tools/stability_bench.py` added: a timed soak that drives the browser
  through navigation, tab open/close churn, private windows, settings
  visits and idle periods while sampling PSS/RSS/USS, process count, file
  descriptors and CPU; it closes the window normally and records the
  result as JSON. A 30-minute run was recorded for this release
  (`artifacts/phase5.1-stability.json`, `docs/PERFORMANCE.md`).
- `docs/LICENSING.md` compares MIT, Apache-2.0, MPL-2.0 and GPL-3.0 and
  lists every file that must agree once the licence is chosen. No licence
  was chosen or added; the README licence section and `packaging/copyright`
  still say the licence is unresolved.
- Settings labels that used to print internal identifiers (`block_third_party`,
  `low_power`, `https_first`, …) now read as sentences; the settings sidebar
  is wide enough for "Tracking protection" and "Website permissions" at
  1024×768.
- CI workflow: top-level `permissions: contents: read`, clippy `--locked`,
  `tools/debian-version.sh` syntax and self-test, a version-ordering and
  package-metadata check, and a packaging-reproducibility check (still not
  run on a hosted runner).
- `build-metadata.txt` now records the Debian runtime dependency fields and
  a note that the WebKitGTK/GTK stack is not bundled; the source snapshot
  hash covers the inputs that determine the executable.

### Earlier development (summarised)

- **Phase 1:** Linux browser on WebKitGTK 4.1 via Tao/Wry with embedded
  HTML/CSS/JS chrome, tabs, omnibox, navigation, find, zoom, print, history.
- **Phase 2:** SQLite persistence (history, bookmarks with Netscape
  import/export, downloads), internal pages, session restore, settings page
  with validated `config.toml`, command palette, configurable keybindings.
- **Phase 3:** Consent centre with every optional sharing category off,
  private windows in a separate process, per-site permission prompts, cookie
  policy and clear-on-exit, local content blocking with exceptions, 26
  generated artwork modes, diagnostics and exports.
- **Phase 3.1:** artwork overhaul (categorised picker, live preview,
  parameters, 26 modes) and repository preparation.
- **Phase 4:** tile-based artwork renderer with performance presets, frame
  dropping and pause when hidden; permission prompt caps and timeouts;
  security, privacy, tracking-protection, dependency and performance audits.
