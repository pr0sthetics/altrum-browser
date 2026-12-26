# Altrum Browser 0.1.0-alpha.1 — release notes

Private alpha. This is the **first packaged alpha** of Altrum Browser, a
terminal-inspired, keyboard-first web browser for Linux, built on WebKitGTK
4.1. It is experimental software for people who want to try it and report
what breaks. It is **not** a hardened, anonymous or production-ready browser,
and it makes no such claim.

## What this release is

- A Debian package: `altrum_0.1.0~alpha.1_amd64.deb` (Linux Mint 22.x,
  Ubuntu 24.04+, Debian 13, x86_64).
- A portable archive: `altrum-0.1.0-alpha.1-linux-x86_64.tar.gz`.
- `SHA256SUMS` and `build-metadata.txt` alongside them.
- The packages are **not signed** and there is no published repository;
  install with `apt install ./altrum_0.1.0~alpha.1_amd64.deb` or run the
  extracted binary. See [INSTALL.md](INSTALL.md).

Altrum uses the system's WebKitGTK 4.1 library. The engine is never bundled:
its security fixes come from your distribution.

## What is new in this alpha (Phase 5)

### Security

- **Permission decisions fail closed.** If the profile database cannot be
  read (locked by another instance, missing or corrupt), stored "always
  allow" decisions are not honoured; the request is denied and a notice says
  the decision could not be verified. When the database is readable again
  the cache is rebuilt.
- **Permission requests are bound to one tab, one document and one origin.**
  The request carries a `DocumentEpoch` that moves on every new document
  (including a same-origin reload or navigation), on web-process termination
  and on tab close. Stale requests are denied without a prompt, a prompt is
  accepted only if its ticket is still current in the same turn before the
  page is granted anything, and a "lasting" decision that cannot be written
  to the database applies to that request only.
- **Unknown permission types are denied.** There is no generic `other`
  grant any more. Requests WebKitGTK reports under a class Altrum does not
  name (install-missing-media-plugins, XR, generic requests) are rejected
  and never stored. Clipboard requests are their own kind.
- **Embedded frames.** Permission requests from a page that contains any
  embedded frame or embedded element are denied, because WebKitGTK does not
  expose which frame asked for most request types. Altrum will not attribute
  a frame's request to the top-level site. The trade-off is that a top-level
  page with any iframe (for example a page with an embedded video) cannot
  get geolocation, notifications or camera prompts in this alpha.
- Regression tests for all of the above (unit and end-to-end).

### Privacy

- **Privacy presets**: Standard (new default), Strict, Maximum and Custom,
  in Settings → Privacy and in the command palette (`privacy.preset.*`).
  A preset changes only the privacy switches; each switch remains
  individually changeable, and changing one makes the preset "custom".
- **Preset names are kept honest (Phase 5.1).** A named preset is kept only
  while every effective value matches it: a config whose values contradict
  its preset is labelled `custom` with one warning, its values are left as
  written and the file is not rewritten on load. An explicit `custom` stays
  `custom`. Choosing a preset writes all of its values. The blocking
  presets follow the same rule (a named blocking preset decides its
  category flags).
- **New-profile defaults**: third-party cookies blocked, Intelligent
  Tracking Prevention on, Global Privacy Control on, Do Not Track off (it
  can be switched on separately), HTTPS-first on, WebRTC on.
- **No fake engine switches (Phase 5.1).** The DNS-prefetch and
  hyperlink-auditing toggles were removed: WebKitGTK 2.48+ deprecates the
  DNS-prefetch setting (getter always `FALSE`) and 2.50+ deprecates the
  hyperlink-auditing setting, which always stays enabled (a real `<a ping>`
  click sent its `POST` on 2.54.5 with the old switch off). Settings shows
  a read-only "limits of this WebKitGTK build" note; old keys load with a
  warning, are ignored and are dropped on the next save.
- **Clear on exit only on the last normal window (Phase 5.1).** Closing one
  of several normal windows on a profile no longer clears cookies or
  storage another window is still using: the closing window leaves a
  pending marker and the last normal window clears before exiting. If
  WebKitGTK reports a failed clear, or the marker cannot be written, the
  window stays open with a notice instead of pretending the data is gone.
- **Existing settings are respected.** Loading a `config.toml` from an
  earlier build never rewrites it: old values are kept and a profile that
  does not match a named preset is labelled "custom".
- **HTTPS-first** no longer rewrites loopback, private, link-local, CGNAT or
  local-name addresses (for example `http://192.168.1.1` or
  `http://router.lan`), only public hostnames.
- A user-facing privacy policy: [PRIVACY-POLICY.md](PRIVACY-POLICY.md). It
  lists what is stored locally, what is sent to websites, search engines and
  WebKitGTK's network activity, and says plainly what Altrum does not
  collect.

### Interface

- Settings rebuilt with a **category sidebar** (General, Appearance, ASCII
  artwork, Performance, Privacy, Tracking protection, Website permissions,
  Data management, Downloads, Keyboard shortcuts, Advanced, About) and a
  **search box** that filters settings as you type (Escape clears it).
- Each privacy switch has an expandable **"what does this change?"**
  explanation.
- The "balanced" artwork performance preset is now described accurately: it
  keeps full resolution and the same look and lowers the frame rate in steps
  when frames run late.

### Performance

- **Aurora** and **Torus** artwork modes do less work per frame with
  bit-for-bit identical output (verified by a frame-buffer comparison):
  measured in Node on the embedded script, Aurora 22.4 → 7.4 ms (−67 %)
  and Torus 18.8 → 15.4 ms (−18 %) per 200×100 frame. In the browser on the
  build machine, Torus was 23 % cheaper (median of interleaved trials, all
  pairs lower), while Aurora's smaller saving was not resolvable above host
  load and WebKit's fixed page-paint cost; see [PERFORMANCE.md](PERFORMANCE.md).
- A memory benchmark tool (`tools/memory_bench.py`) and results for empty
  window, one site, five and ten tabs, tab churn, a 120-second soak, a
  second window and private windows are in [PERFORMANCE.md](PERFORMANCE.md).

### Distribution and documentation

- Version `0.1.0-alpha.1`; packaging script `tools/build-package.sh`;
  desktop entry; generated icons; Debian copyright file that states the
  licence is unresolved.
- New documents: [INSTALL.md](INSTALL.md), [PLATFORMS.md](PLATFORMS.md),
  [PRIVACY-POLICY.md](PRIVACY-POLICY.md), [ALPHA-RELEASE-NOTES.md](ALPHA-RELEASE-NOTES.md)
  (this file), `SECURITY.md`, `CONTRIBUTING.md`, `CHANGELOG.md`.
- The README is now a short overview; the previous full README is kept as
  [MANUAL.md](MANUAL.md).
- CI workflow extended with packaging, checksum and dependency-audit steps;
  **it has not been run on a hosted runner** (there is no public repository
  yet).

## What Altrum already did before this alpha

Tabs, omnibox with search, back/forward/reload, find in page, zoom,
printing, session restore; local SQLite history, bookmarks with Netscape
HTML import/export and download history; internal pages
(`browser://newtab/`, `/history`, `/bookmarks`, `/downloads`, `/settings`,
`/about`); command palette and remappable keybindings; consent centre with
every optional sharing category off and no endpoint to send anything to;
private windows in a separate process; per-origin permission prompts;
cookie policy and clear-on-exit; local content blocking (100 rules standard,
118 strict) with host exceptions; 26 generated ASCII artwork modes with
quality / balanced / low-power / custom presets.

## Known limitations of this alpha

See [LIMITATIONS.md](LIMITATIONS.md) for the full register with severity.
The most important:

- **Not verified on Ubuntu 24.04, Wayland, HiDPI or audio hardware.**
  Automated testing ran on Debian testing x86_64 under X11 (nested Xephyr,
  no window manager, no GPU, no audio). The package was installed with
  `apt-get` and launched on Linux Mint 22.3 (WebKitGTK 2.50.3) and Debian 13
  (WebKitGTK 2.54.5) inside isolated root filesystems, where it rendered a
  local page; no public site was loaded there. Ubuntu 24.04 is expected to
  work from the package's dependencies, but its own base packages failed to
  configure in the unprivileged test container, so it was not verified. A
  real desktop session with a window manager and a menu click were not
  tested.
- **Package lifecycle was tested on one distribution.** `apt-get install`,
  remove (profile kept), reinstall, upgrade to a test `0.1.0~alpha.2` and
  refusal of a plain downgrade were exercised on Linux Mint 22.3; install
  and reinstall on Debian 13. The `.desktop` entry passes
  `desktop-file-validate`, but launching it from a menu was not tried.
- **No licence has been published.** `Cargo.toml` names MIT as the
  intention; there is no `LICENSE` file. Until the owner adds one, no
  rights are granted and the package's copyright file says "UNRESOLVED".
  This blocks public distribution.
- **No public repository, issue tracker or security contact.** No hosted CI
  run, no signed packages, no release key.
- **Memory grows with open tabs.** Each loaded site tab gets its own WebKit
  web process, and Altrum does not pool, suspend or discard tabs. Measured
  with small local pages: an empty window is about 292 MB PSS (548 MB RSS,
  4 processes) and each extra site tab adds about 52 MB PSS (189 MB RSS).
  Most of the memory is WebKitGTK, not Altrum's own process; no
  "lightweight" claim is made.
- **Tracking protection** is a small curated list, not EasyList/EasyPrivacy.
  A downloaded-list integration is designed (licensing, conversion, update
  flow) but not implemented; no element hiding; no blocked-request counts
  (WebKitGTK exposes none).
- **GPC and DNT are JavaScript signals only**; WebKitGTK has no API for the
  `Sec-GPC` or `DNT` HTTP headers. Hyperlink auditing (`<a ping>`) is always
  enabled by WebKitGTK 2.50+ and cannot be switched off; the DNS-prefetch
  setting is a deprecated no-op whose getter always reports `FALSE`. Altrum
  offers no switches for either and says so in Settings.
- **Cookie blocking is about cookies**, not every kind of storage.
- **Permission requests from pages with embedded frames are denied**, and
  revocation is future-only (a page already using a permission keeps it
  until it reloads).
- **No extensions, sync, proxy/VPN, password manager, PDF viewer controls,
  bookmarks bar or tab groups.**
- **Compatibility** was checked on a small set of public sites and local
  fixtures only; video/DRM, WebGL-heavy sites, logins and uploads on public
  sites were not tested. On the final candidate, Wikipedia and DuckDuckGo
  (no-JavaScript HTML) worked interactively including search, text copy,
  back/forward and paste into a local form; MDN rendered and scrolled;
  GitHub's cookie banner could be rejected but its hero headline was not
  seen; YouTube and Reddit rendered their signed-out shells, and Reddit's
  embedded ad video reported that it could not be played. See
  [COMPATIBILITY.md](COMPATIBILITY.md).
- **Memory**: an empty window uses about 292 MB PSS (224 MB USS/private,
  548 MB RSS, 4 processes) here, a standalone private window about 302 MB
  PSS; numbers and method are in [PERFORMANCE.md](PERFORMANCE.md). No claim
  of being "lightweight" is made.
- **Accessibility**: keyboard navigation, focus outlines, labels and help
  text were implemented and checked by inspection, but no screen reader
  (Orca/AT-SPI) test was performed.

## How this release was checked

These results describe the Bowser build before the rename.

All checks below were run on the **final candidate** binary
`target/release/bowser` (5,009,896 bytes, sha256 `b4f467db…`) or on the
final packages built from it (`SHA256SUMS` in `dist/`).

- `cargo fmt --all -- --check`; `cargo clippy --locked --all-targets
  --all-features -- -D warnings`; `cargo test --locked`: **194 unit tests
  passed**, 0 failed; debug and release builds from the frozen source.
- `node --check src/ui/assets/app.js`, shell and Python syntax checks
  (`sh -n run.sh`, `bash -n` for the test/tool scripts,
  `py_compile` for the Python tools and fixture server),
  `desktop-file-validate packaging/bowser.desktop` and
  `tools/debian-version.sh --self-test`.
- `tests/e2e/run.sh` against the final release binary with local fixtures
  only: **435 checks, 435 passed, 0 failed** (the full list is in
  [VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md)).
- Real `apt-get` installation of the Debian package in isolated
  **Linux Mint 22.3** and **Debian 13** root filesystems: install, launch
  and render a local page; on Mint also remove (profile kept), reinstall,
  upgrade to a test `0.1.0~alpha.2` and refusal of a plain downgrade. The
  final package was reinstalled and launched in both afterwards. Ubuntu
  24.04 could not complete installation in the unprivileged container and
  is marked untested. Details: [INSTALL.md](INSTALL.md).
- Package reproducibility: two consecutive builds of `tools/build-package.sh`
  produced byte-identical packages, checksums and metadata; a release build
  in a clean separate target directory reproduced the binary byte for byte.
- Performance and stability on the final binary: the 18-cell artwork CPU
  matrix and a **30-minute stability soak** with rapid tabs, navigation,
  private windows and settings (245 of 246 scripted actions succeeded; one
  navigation step timed out; memory flat over the 20-minute idle phase; all
  processes exited on close). Figures: [PERFORMANCE.md](PERFORMANCE.md) §9.
- Public-site compatibility smoke check of ten sites plus the invalid-host
  error page, an interactive session on several sites (Wikipedia,
  DuckDuckGo HTML, MDN, GitHub, YouTube, Reddit) and a local paste fixture;
  classified in [COMPATIBILITY.md](COMPATIBILITY.md) §6.
- Dependency advisories checked manually against RustSec (no `cargo-audit`
  in the build environment); details in [DEPENDENCIES.md](DEPENDENCIES.md).
- The hosted CI workflow was reviewed and hardened but **has not run** on
  hosted runners, and no third-party security review has been done.

## Feedback

There is no public tracker yet. Report problems to whoever gave you the
build; for security problems see `SECURITY.md`.
