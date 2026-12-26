# Altrum Browser

*Your web. Your rules.*

A terminal-inspired, keyboard-first desktop web browser for Linux. Altrum puts
a real web engine — WebKitGTK 4.1, embedded through Wry/Tao — behind an
original character-cell interface: monospace everywhere, thin borders, a
near-black palette and an amber accent.

**Status: experimental alpha (0.1.0-alpha.1).** Altrum browses everyday
http(s) pages, but it is not finished software and not a hardened or
anonymous browser. Read [Limitations](#known-limitations) before relying on
it for anything.

> Screenshots show the earlier Bowser build. See [profile compatibility](docs/INSTALL.md#upgrading-from-bowser) for existing installations.

![New-tab page with generated ASCII artwork](artifacts/phase5.1-newtab-1366.png)

## What it is

- **Tabs, omnibox, find, zoom, print, back/forward, reload**, and session
  restore over http(s) pages.
- **Local-only data**: history, bookmarks (with Netscape HTML import and
  export), downloads, session, settings, permissions and cookies stay in
  your own home directory. Altrum has no server, no telemetry, no analytics
  and no ads.
- **Privacy controls that say what they do**: privacy presets (Standard,
  Strict, Maximum, Custom), third-party cookie blocking by default,
  Intelligent Tracking Prevention, Global Privacy Control and Do Not Track
  as JavaScript-level signals (not HTTP headers), HTTPS-first for public
  hosts, an optional WebRTC switch, clear-on-exit that only runs when the
  last normal window on a profile closes, and a consent centre whose
  optional data-sharing categories are all off. Settings shows a read-only
  engine-limits note for the two WebKitGTK network settings Altrum cannot
  control (hyperlink auditing is always on; the DNS-prefetch setting is a
  deprecated no-op) instead of switches that would do nothing.
- **Website permissions** asked per origin (geolocation, notifications,
  camera, microphone, clipboard, …) with a fail-closed stored-decision cache
  and requests bound to one tab, document and origin.
- **Private windows** in a separate, short-lived process with temporary
  storage; they hide activity from the next person at the computer, not from
  websites or your network.
- **Local tracking protection** through WebKitGTK's content blocker with a
  curated rule list bundled in the binary. No filter list is downloaded and
  no blocked-request counts are claimed.
- **Twenty-six generated ASCII artwork modes** behind the new-tab page, with
  quality, balanced, low-power and custom performance presets, a picker with
  live preview, and reduced-motion handling.

## Interface

The whole browser is keyboard-first. Press **F1** for help, **Ctrl+Shift+P**
for the command palette, **Ctrl+L** for the address bar. The defaults:

| Keys | Action |
| --- | --- |
| Ctrl+T / Ctrl+W / Ctrl+Shift+T | new tab / close tab / reopen closed tab |
| Ctrl+L | focus the address and search bar |
| Ctrl+Tab / Ctrl+Shift+Tab | next / previous tab (most-recently-used) |
| Ctrl+R / Ctrl+Shift+R | reload / reload without cache |
| Alt+Left / Alt+Right | back / forward |
| Ctrl+F / Ctrl+P / Ctrl++ / Ctrl+- / Ctrl+0 | find / print / zoom |
| Ctrl+D / Ctrl+H / Ctrl+Shift+O / Ctrl+J | bookmark / history / bookmarks / downloads |
| Ctrl+Shift+P / Ctrl+Shift+N | command palette / new private window |

Every shortcut can be changed in Settings → Keyboard shortcuts. Internal
pages: `browser://newtab/`, `/history`, `/bookmarks`, `/downloads`,
`/settings`, `/about`.

## Privacy philosophy

Altrum exists on your machine, not on someone else's server. Nothing optional
is on until you turn it on, declining costs no feature, and the settings page
explains each switch in plain words. It makes no anonymity claims: browsing
cannot work without talking to websites and DNS resolvers, and Altrum has no
proxy or VPN. The user-facing policy is [docs/PRIVACY-POLICY.md](docs/PRIVACY-POLICY.md);
the technical audit is [docs/PRIVACY.md](docs/PRIVACY.md).

## Screenshots

| | |
| --- | --- |
| ![Settings, Privacy section at 1024×768](artifacts/phase5.1-settings-privacy-1024.png) | ![Settings, Tracking protection section](artifacts/phase5.1-settings-tracking.png) |
| Settings → Privacy at 1024×768: readable labels, preset row, honest engine-limits note | Settings → Tracking protection with the blocking-preset explanation |
| ![Wikipedia article in Altrum](artifacts/phase5.1-compat-wikipedia.png) | ![The package-installed browser on Linux Mint 22.3 loading a fixture page](artifacts/phase5.1-mint-installed.png) |
| en.wikipedia.org/wiki/WebKit (final candidate) | The Debian package installed on Linux Mint 22.3, browsing a local fixture |

More screenshots are in [artifacts/](artifacts/) and in the
[full manual](docs/MANUAL.md).

## Install

Pre-built alpha packages are described in [docs/INSTALL.md](docs/INSTALL.md):
a Debian package for Linux Mint / Ubuntu / Debian and a portable archive.
Altrum uses the system WebKitGTK 4.1 library, which carries its own security
updates from your distribution — the engine is never bundled.

```sh
sudo apt install ./altrum_0.1.0~alpha.1_amd64.deb   # Debian package (tilde = pre-release)
tar -xzf altrum-0.1.0-alpha.1-linux-x86_64.tar.gz   # or the portable archive
```

## Build from source

Requirements: Linux, GTK 3.24+, WebKitGTK 4.1 development files, a C compiler,
`pkg-config`, and Rust 1.92 or newer (`rust-toolchain.toml` pins 1.100.1).
On Debian/Ubuntu: `libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev
libsoup-3.0-dev`.

```sh
./run.sh                     # builds target/release/altrum, then runs it
cargo build --release --locked && ./target/release/altrum
```

Checks used for every change (wired in `.github/workflows/ci.yml`, which has
not yet run on a hosted runner):

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --locked && cargo build --release --locked
node --check src/ui/assets/app.js
sh -n run.sh && bash -n tests/e2e/run.sh tools/build-package.sh tools/debian-version.sh
bash tools/debian-version.sh --self-test     # Debian version ordering (needs dpkg)
python3 -m py_compile tests/e2e/server.py tools/memory_bench.py tools/stability_bench.py packaging/make_icons.py
desktop-file-validate packaging/altrum.desktop
bash tests/e2e/run.sh        # needs python3, openssl, xdotool and an X display
tools/build-package.sh       # after the release build; writes dist/
```

## Platforms

Linux with X11 is what has been tested: on Debian testing with WebKitGTK
4.1 2.54.5 and GTK 3.24 (under Xephyr for the automated checks, without a
window manager), and with the Debian package installed through `apt` and
launched inside isolated Linux Mint 22.3 (WebKitGTK 2.50.3) and Debian 13
(WebKitGTK 2.54.5) root filesystems, where it rendered a local fixture page
([docs/INSTALL.md](docs/INSTALL.md)). Ubuntu 24.04 is a primary target by
package compatibility but could not complete installation in the
unprivileged test container. Wayland, HiDPI scaling, audio/video playback
and screen readers are untested. Details and the tested / expected /
unsupported table are in [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) and
[docs/PLATFORMS.md](docs/PLATFORMS.md).

## Known limitations

- Experimental alpha: features and data formats may change between releases.
- No extensions, sync, proxy/VPN, tab groups, bookmarks bar, PDF viewer
  controls or password manager.
- Tracking protection is a small curated list, not EasyList/EasyPrivacy; a
  downloaded list integration is designed but not implemented, and no
  page-element hiding exists.
- Cookie blocking affects cookies, not every kind of storage; GPC and DNT
  are JavaScript signals only; WebKitGTK does not expose request-level
  blocking counts.
- Memory is dominated by WebKitGTK: an empty window is about 292 MB PSS
  (548 MB RSS, 4 processes) and each additional loaded site tab adds about
  52 MB PSS in its own web process, measured with small local pages. Altrum
  does not pool, suspend or discard tabs, and makes no "lightweight" claim.
  Figures and method are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
- Wayland, HiDPI, real audio/video output, printing to a real printer,
  screen readers and non-X11 window managers are unverified.

The full list, with severity, is in [docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## Project documents

- [docs/INSTALL.md](docs/INSTALL.md) — install, uninstall, data directories
- [docs/ALPHA-RELEASE-NOTES.md](docs/ALPHA-RELEASE-NOTES.md) — what this alpha contains
- [docs/PRIVACY-POLICY.md](docs/PRIVACY-POLICY.md) — user-facing privacy policy
- [docs/PRIVACY.md](docs/PRIVACY.md) — privacy audit and presets
- [docs/SECURITY-AUDIT.md](docs/SECURITY-AUDIT.md) — trust model, findings, fixes
- [SECURITY.md](SECURITY.md) — reporting and update process
- [docs/TRACKING-PROTECTION.md](docs/TRACKING-PROTECTION.md) — lists, limits, integration design
- [docs/PERFORMANCE.md](docs/PERFORMANCE.md) — CPU, memory and artwork measurements
- [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) — site and platform compatibility
- [docs/PLATFORMS.md](docs/PLATFORMS.md) — Linux distributions, display servers, desktops
- [docs/ALPHA-READINESS.md](docs/ALPHA-READINESS.md) — gate-by-gate readiness assessment
- [docs/LIMITATIONS.md](docs/LIMITATIONS.md) — everything known to be missing or weak
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — design record
- [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md) — dependencies, audits, licences
- [docs/MANUAL.md](docs/MANUAL.md) — the full reference manual (every feature, setting, page)
- [docs/VERIFICATION-HISTORY.md](docs/VERIFICATION-HISTORY.md) — verification record by phase
- [docs/ARTWORK-REFERENCES.md](docs/ARTWORK-REFERENCES.md) — artwork influences and licences
- [CHANGELOG.md](CHANGELOG.md) — release history
- [CONTRIBUTING.md](CONTRIBUTING.md) — how to build, test and contribute
- [docs/REPOSITORY.md](docs/REPOSITORY.md) — repository hygiene, version-control status and release plan
- [docs/LICENSING.md](docs/LICENSING.md) — licence options compared, consistency checklist, missing identity details

## Licence

**No licence file has been published yet.** `Cargo.toml` declares MIT as the
intended licence, but adding a `LICENSE` file is an owner decision that has
not been made. Until one is added, the repository is not legally usable as
open source. Third-party acknowledgements are listed in
[docs/ARTWORK-REFERENCES.md](docs/ARTWORK-REFERENCES.md) and
[docs/DEPENDENCIES.md](docs/DEPENDENCIES.md). [docs/LICENSING.md](docs/LICENSING.md)
compares MIT, Apache-2.0, MPL-2.0 and GPL-3.0 and lists every file that has
to change once the licence is chosen.
