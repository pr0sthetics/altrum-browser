# Contributing to Bowser

Bowser is an experimental alpha and currently has no published licence
(see [Licence](#licence) below). This file describes how the project is
built, tested and kept consistent so that a change can be reviewed quickly.

## Before you start

- No public repository or issue tracker exists yet. Until one is published,
  changes live as patches to the local source tree.
- Licensing has **not** been settled: `Cargo.toml` names MIT as the intended
  licence but there is no `LICENSE` file. Do not assume a licence for new
  code, and do not copy code from elsewhere into this project.

## Build

Requirements: Linux, GTK 3.24+, WebKitGTK 4.1 development packages, a C
compiler, `pkg-config`, and Rust 1.92+ (`rust-toolchain.toml` pins the tested
compiler). On Debian/Ubuntu: `libgtk-3-dev libwebkit2gtk-4.1-dev
libjavascriptcoregtk-4.1-dev libsoup-3.0-dev`.

```sh
cargo build --locked            # debug
cargo build --release --locked  # release (embedded JS/CSS are compiled in)
./run.sh                        # rebuild when needed, then launch
```

The interface JavaScript and CSS in `src/ui/assets/` are embedded with
`include_str!`, so a change there needs a rebuild before it shows up in the
browser.

## Checks every change must pass

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --locked && cargo build --release --locked
node --check src/ui/assets/app.js
sh -n run.sh
bash -n tests/e2e/run.sh tests/compat/smoke.sh tools/build-package.sh tools/debian-version.sh
bash tools/debian-version.sh --self-test     # Debian version ordering (needs dpkg)
python3 -m py_compile tests/e2e/server.py tools/memory_bench.py tools/stability_bench.py packaging/make_icons.py
desktop-file-validate packaging/bowser.desktop
bash tests/e2e/run.sh      # real binary, local fixtures only, 10–20 minutes
tools/build-package.sh    # release only: rebuilds dist/ from target/release/bowser
```

`tests/e2e/run.sh` needs `python3`, `openssl`, `xdotool` and an X11 display
(`Xvfb` works; `tests/e2e/run.sh` starts one when `DISPLAY` is unset). The
suite only talks to `127.0.0.1`.

## Ground rules

- **Do not weaken a check to make it pass.** If a test is flaky, document
  the cause in the test and in `docs/COMPATIBILITY.md`; fix the timing or the
  source of the race rather than loosening the assertion.
- **Tests must be reproducible offline.** Anything touching the network must
  use the local fixture server (`tests/e2e/server.py`). Do not add steps
  that log into real accounts or contact third-party sites.
- **Defaults stay private.** Any optional data collection is off by default,
  has no endpoint in this codebase, and needs an honest explanation next to
  the switch. Never add telemetry, analytics, update pings or silent
  downloads.
- **Existing user preferences are never rewritten by a load.** New settings
  need defaults for new profiles and must leave old `config.toml` values
  untouched.
- **Fail closed.** If a security decision cannot be verified (permission
  store unreadable, unknown request type, unverifiable frame), deny it and
  tell the user why. Keep privileged operations behind the existing
  validated command boundary.
- **Never commit secrets or personal data.** Profiles, databases, session
  files, downloads, screenshots of your own browsing, keys and tokens are
  listed in `.gitignore`; keep it that way.
- **Plain language in user-facing text.** No "hardened", "anonymous",
  "military-grade" or "nothing ever leaves your device" claims. Say what is
  verified and what is not.

## Documentation

When behaviour changes, update the documents that describe it:

| Change | Update |
| --- | --- |
| user-visible feature or setting | `docs/MANUAL.md`, `docs/ARCHITECTURE.md` |
| privacy default or data flow | `docs/PRIVACY.md`, `docs/PRIVACY-POLICY.md` |
| security-relevant behaviour | `docs/SECURITY-AUDIT.md`, `docs/LIMITATIONS.md` |
| tests or verification | `docs/VERIFICATION-HISTORY.md`, `docs/COMPATIBILITY.md` |
| performance claims | `docs/PERFORMANCE.md` with method and numbers |
| release contents | `CHANGELOG.md`, `docs/ALPHA-RELEASE-NOTES.md` |

## Licence

`Cargo.toml` declares `license = "MIT"`, but no `LICENSE` file has been
published and the owner has not approved one. Until that decision is made,
assume no rights are granted (see the Licence section of the README).
