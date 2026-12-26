# Dependencies and supply chain

State at Phase 4 (2026-12-25). `Cargo.toml` and `Cargo.lock` were **not
changed in Phase 4**: no blind upgrades were made. The tree was reviewed as
it stands.

## 1. Direct dependencies

| Crate | Cargo.toml requirement | Locked version | Role |
| --- | --- | --- | --- |
| `serde` | `1.0` (derive) | 1.0.230 | (De)serialisation for IPC, config, session, database rows |
| `serde_json` | `1.0` | 1.0.157 | JSON for UI snapshots, content-blocker rules, diagnostics |
| `tao` | `0.38.0` | 0.38.0 | Window and event loop (GTK 3 backend on Linux) |
| `wry` | `0.58.2` | 0.58.2 | WebView embedding on top of WebKitGTK |
| `toml` | `0.9` | 0.9.12+spec-1.1.0 (and 1.2.3 transitively) | `config.toml` parsing/writing |
| `url` | `2.5` | 2.5.9 | URL parsing and origin comparison (WHATWG URL) |
| `rusqlite` | `0.44` (bundled, functions) | 0.44.0 | Local SQLite database (history, bookmarks, downloads, permissions, instances) |
| `gtk` (Linux only) | `0.19` | 0.19.0 | GTK 3 widgets for the window/overlay integration |
| `webkit2gtk` (Linux only) | `3` (feature `v2_40`) | 3.1.0 | WebKitGTK API bindings (plus `webkit2gtk-sys` 3.1.0, `javascriptcore-rs` 2.1.0) |

`Cargo.lock` contains 262 package entries (273 name/version pairs counting
duplicates): the direct crates plus their transitive dependencies (glib/gio
0.22.11, soup3 0.9.0, http 1.6.0, and the usual serde/url/toml/SQLite/wry
trees). The bundled SQLite amalgamation is compiled through
`libsqlite3-sys` 0.41.0, so the SQLite version is fixed by the lock file
rather than by the system library.

There is **no HTTP client crate, no async runtime, no analytics, crash
reporting or update crate** in the dependency list. Altrum's own network
activity is limited to what WebKitGTK does on behalf of page loads.

## 2. Toolchain

- `rust-toolchain.toml` pins `channel = "1.100.1"` with `rustfmt` and
  `clippy`; the tested compiler is rustc 1.100.1 (20ddd0171 2026-11-25).
- `Cargo.toml` declares `rust-version = "1.92"`, `edition = "2021"`,
  `publish = false`, `license = "MIT"`.
- CI (`.github/workflows/ci.yml`) installs `dtolnay/rust-toolchain@1.100.1`
  to match.

## 3. RustSec advisory check (manual, not `cargo-audit`)

`cargo-audit` and `cargo-deny` are not installed in the development
environment, so a full `cargo-audit` run is **not claimed**. Instead:

- The RustSec advisory database was fetched from
  `https://github.com/rustsec/advisory-db` (main branch snapshot) on
  2026-12-25 19:23 UTC: 1,647 non-withdrawn advisories in `crates/`.
- Every locked package name/version (273 pairs) was matched against each
  advisory's `package` and `patched` requirements using a small local
  matcher that understands `>=`, `>`, `<=`, `<`, `=`, `^` and `~`
  requirements. Withdrawn advisories were excluded.
- **Result: 0 vulnerability advisories and 0 non-withdrawn informational
  advisories match the locked versions.**
- Two clusters were looked at specifically:
  - `gtk`/`gdk`/`atk`/`gtk-sys`/… 0.19: the "unmaintained" advisories
    (RUSTSEC-2024-0411…0420) were **withdrawn on 2026-08-14** because the
    gtk-rs repository resumed development. They are not counted.
  - `dirs` 7.0.0: RUSTSEC-2020-0053 was withdrawn on 2021-04-19; not
    counted. `dirs` is a transitive dependency (it is not used directly in
    `src/`).
- The matcher was checked against synthetic in-range versions and against
  the real advisory metadata layout before trusting the zero result.

**Limits.** This is a snapshot check, not a continuous one. It does not
cover advisories published after 2026-12-25, does not check licence
compatibility (below), does not scan for malware/typosquatting beyond the
lock file, and does not review `unsafe`/FFI code in dependencies. When the
repository is hosted, the recommendation is to add `cargo-audit` (or
`cargo-deny`) as a scheduled/CI job so advisories are seen as they arrive.

## 4. WebKitGTK and the system stack

Altrum does not bundle or patch a browser engine. Pages are rendered by
the distribution's WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`) and GTK 3; their
security fixes arrive through the distribution's package updates, **not**
through Altrum releases. A Altrum release can only be as secure as the
WebKitGTK installed on the system.

Versions on the development machine (`pkg-config --modversion`,
`dpkg -l`):

| Library | Version |
| --- | --- |
| WebKitGTK 4.1 (`webkit2gtk-4.1`, `javascriptcoregtk-4.1`) | 2.54.5 (`2.54.5-1~deb13u1`) |
| GTK 3 | 3.24.49 |
| libsoup 3 | 3.6.5 |
| GLib | 2.84.4 |

The crate requests the `v2_40` API level (WebKitGTK 2.40 or newer at
build time); 2.54.5 is the only version the Phase 4 work was tested
against. Some behaviour that matters to privacy and security is
engine-version dependent (ITP, cookie policy, content-filter syntax, the
permission request classes), so an older WebKitGTK is not a supported
configuration for this alpha even if it compiles.

What to tell users: install updates for `libwebkit2gtk-4.1-0` (and the
GTK/GLib stack) through the distribution's normal update mechanism;
updating Altrum alone does not update the engine. A future release should
show the running WebKitGTK version in Settings → About/Diagnostics and
warn below a minimum.

## 5. Licensing status

- `Cargo.toml` says `license = "MIT"`, but the repository has **no
  `LICENSE` file** and no `THIRD-PARTY-NOTICES`/`CREDITS` file.
- The licences of the 260-odd transitive crates were not audited in this
  phase (that is a `cargo-deny`/`cargo-about` job, and it needs the
  project licence decision first). Most of the tree is MIT/Apache-2.0, but
  that is an expectation to verify, not a finding.
- Adding third-party filter lists (EasyList/EasyPrivacy are GPLv3+/CC
  BY-SA 3.0+) would add attribution and share-alike obligations — see
  `docs/TRACKING-PROTECTION.md` §2.1.

These are owner decisions: choosing and adding a `LICENSE` file, confirming
`license = "MIT"`, and approving any third-party data or attribution. No
licence file was added or changed in Phase 4.

## 6. CI

`.github/workflows/ci.yml` has two jobs on `ubuntu-24.04`:

1. **check** — installs `libgtk-3-dev libwebkit2gtk-4.1-dev` (Ubuntu 24.04
   packages, i.e. older than the 2.54.5 tested locally — expect possible
   behaviour differences in e2e, not in unit tests), Rust 1.100.1, then
   `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D
   warnings`, `cargo test --locked`, debug build, release build, `node
   --check` on the embedded JS, `sh -n run.sh`, and (added in Phase 4)
   `bash -n tests/e2e/run.sh` and `python3 -m py_compile
   tests/e2e/server.py`.
2. **e2e** — installs Xvfb, xdotool, xclip, openssl, builds the release
   binary and runs `tests/e2e/run.sh` without a display; the script starts
   its own Xvfb and local fixtures. `timeout-minutes: 20`; the local suite
   takes about 9–10 minutes with 318 checks before Phase 4 and longer with
   the Phase 4 section, so the margin is adequate but not generous.

**These workflow steps have never run on GitHub's runners**: the workspace
is not a git repository and no remote exists. They mirror the local check
list, which is what has actually been executed (see README "Verified in
the development environment"). CI itself is therefore *implemented, not
run*. Risks noted: Ubuntu 24.04's WebKitGTK is older than 2.54.5, and
`xdotool` on the runner uses the default `xclip` typing path (the local
runs used a newer xdotool build under `/tmp/opencode/xdo`); e2e timing
sensitivity on a slower runner was not measured. The e2e job does not run
`cargo-audit`; adding it there is recommended once hosting exists.
## 7. Phase 5 update (2026-12-25)

- **No dependency was added, removed or upgraded in Phase 5.** The only
  change to `Cargo.lock` is the `altrum` package's own version
  (`0.1.0` → `0.1.0-alpha.1`). The crate list, versions and the manual
  RustSec result in §3 are unchanged; `cargo-audit`/`cargo-deny` were
  still not installed, and the scan was not repeated because nothing in the
  dependency set changed. Treat it as valid for the same lock file.
- **No new runtime libraries.** `readelf -d target/release/altrum` lists
  the same direct `NEEDED` libraries as in Phase 4 (webkit2gtk-4.1, gtk-3,
  gdk-3, cairo, gdk_pixbuf, soup-3.0, gio, javascriptcoregtk-4.1, gobject,
  glib, dbus-1, gcc_s, m, libc). The highest glibc symbol version required is
  `GLIBC_2.39`. The binary is stripped by the release profile.
- **Debian package runtime dependencies** (from the `Depends` field built by
  `tools/build-package.sh`): `libc6 (>= 2.39)`, `libgcc-s1`,
  `libglib2.0-0t64 | libglib2.0-0`, `libgtk-3-0t64 | libgtk-3-0`,
  `libwebkit2gtk-4.1-0`, `libjavascriptcoregtk-4.1-0`, `libsoup-3.0-0`,
  `libdbus-1-3`; `Recommends: xdg-utils`. The alternatives in the glib and
  GTK names cover the t64 transition (Debian 13 / Ubuntu 24.04 use the
  `t64` names, older releases do not). Tested versions on the build machine:
  `libgtk-3-0t64 3.24.49-3`, `libwebkit2gtk-4.1-0 2.54.5-1~deb13u1`,
  `libjavascriptcoregtk-4.1-0 2.54.5-1~deb13u1`, `libsoup-3.0-0 3.6.5-3`.
- **Optional build/packaging tools** (not runtime dependencies):
  `dpkg-deb`, `tar`, `gzip`, `xz`, `sha256sum`, `desktop-file-validate`
  (validation only) and Pillow for `packaging/make_icons.py` (icons are
  committed, so it is not needed to build).
- **CI definition** (§6) now has four jobs: `check` (adds `bash -n
  tools/build-package.sh`, `py_compile` of `tools/memory_bench.py` and
  `packaging/make_icons.py`, and `desktop-file-validate`), `e2e`,
  `package` (builds the release binary, runs `tools/build-package.sh`,
  verifies `SHA256SUMS`, inspects the `.deb` with `dpkg-deb`, checks
  `ldd` for missing libraries, lists the tarball, uploads `dist/` as an
  artifact) and `audit` (installs `cargo-audit --locked` and runs `cargo
  audit`). None of the four has run on a hosted runner; the `package` and
  `audit` jobs are unverified even indirectly, and the `package` job
  builds for Ubuntu 24.04's WebKitGTK (older than the 2.54.5 tested here),
  which is compatible with the declared `Depends` but not exercised.
- **Licensing status is unchanged**: `Cargo.toml` says `license = "MIT"`,
  there is no `LICENSE` file, and `packaging/copyright` states
  `License: UNRESOLVED` on purpose. The bundled SQLite amalgamation is
  public domain; the third-party crate licences recorded in §5 are
  unaffected. No third-party filter list is bundled or downloaded.
- **Package maintainer field** is a placeholder
  (`maintainer@altrum.invalid`) because no maintainer address has been
  published; it must be replaced before any public upload.

## 8. Phase 5.1 update (2026-12-25)

- **No crate was added, removed or upgraded in Phase 5.1.** `Cargo.toml` and
  `Cargo.lock` are unchanged since the Phase 5 update (§7); the lock file has
  not been edited since the manual RustSec lookup in §3, so that result is
  the one that covers the final binary. `cargo-audit` / `cargo-deny` were
  still not installed here and no new live advisory lookup was performed;
  the `audit` CI job remains unrun.
- **System stack actually present when the package was installed** (from
  `dpkg -l` inside each distribution root filesystem, Phase 5.1 install
  test):

  | Library | Linux Mint 22.3 (Zena) | Debian 13 (trixie) | Build host (LMDE 7) |
  | --- | --- | --- | --- |
  | `libwebkit2gtk-4.1-0` | 2.50.3-0ubuntu0.24.04.1 | 2.54.5-1~deb13u1 | 2.54.5-1~deb13u1 |
  | `libgtk-3-0t64` | 3.24.41-4ubuntu1.3 | 3.24.49-3 | 3.24.49-3 |
  | `libsoup-3.0-0` | 3.4.4-5ubuntu0.6 | 3.6.5-3 | 3.6.5-3 |
  | `libc6` | 2.39-0ubuntu8.6 | 2.41-12+deb13u6 | 2.41-12+deb13u6 |

  Both installations satisfy the package's `Depends` (`libc6 (>= 2.39)` and
  the WebKitGTK 4.1 / GTK 3 / libsoup 3 / glib / gcc-s1 names), `apt-get`
  resolved them without extra prompts and `ldd` reported no missing
  libraries. On both, the installed `/usr/bin/altrum` opened its window and
  rendered a local fixture page ([INSTALL.md](INSTALL.md#install-results-phase-51)).
  Because the first real run on WebKitGTK 2.50.3 was a single fixture page,
  behaviour differences between 2.50.3 and 2.54.5 on real sites are **NOT
  TESTED**. Ubuntu 24.04 could not complete installation in the
  unprivileged test container (its own base packages fail to configure
  there), so its runtime stack was not exercised.
- **Engine settings that changed status:** on WebKitGTK 2.48+ DNS
  prefetching and on 2.50+ hyperlink auditing are deprecated no-ops. Altrum
  0.1.0-alpha.1 no longer sets or exposes either, so the 2.50.3/2.54.5 span
  behaves the same for these two controls.
- **Build/packaging tools:** unchanged (`dpkg-deb`, `tar`, `gzip`, `xz`,
  `sha256sum`, optional `desktop-file-validate`). `tools/debian-version.sh`
  is plain bash; its `--self-test` uses `dpkg --compare-versions`.
  `tools/stability_bench.py` uses the Python standard library and imports
  `tools/memory_bench.py`; no new third-party Python package.
- **CI definition** now has a top-level `permissions: contents: read` and
  four jobs, none yet run on a hosted runner: `check` (clippy `--locked`,
  `bash -n` and `--self-test` for `tools/debian-version.sh`,
  `py_compile` for `tools/stability_bench.py`, JS/shell/Python and desktop
  entry syntax, a "Check version ordering and package metadata" step that
  compares `Cargo.toml` with the `.deb` control field and filename and
  proves `0.1.0~alpha.1 < 0.1.0~alpha.2 < 0.1.0~beta.1 < 0.1.0~rc.1 < 0.1.0`
  with `dpkg --compare-versions`); `e2e`; `package` (adds the ordering check
  and a "Check packaging reproducibility" step that rebuilds and compares
  `SHA256SUMS`); `audit`. Third-party actions are referenced by release tags
  (`actions/checkout@v4`, `actions/upload-artifact@v4`,
  `dtolnay/rust-toolchain@1.100.1`), not commit SHA; pinning them to SHAs
  is left for when the repository exists and the owner can review updates.
- **Licensing status is unchanged:** `Cargo.toml` still says
  `license = "MIT"`, there is no `LICENSE` file, `packaging/copyright` still
  says `License: UNRESOLVED`, and the maintainer address is still the
  placeholder `maintainer@altrum.invalid`. [LICENSING.md](LICENSING.md) now
  compares MIT, Apache-2.0, MPL-2.0 and GPL-3.0 and lists the files that
  must be made consistent once the owner decides. No third-party filter
  list is bundled or downloaded.


