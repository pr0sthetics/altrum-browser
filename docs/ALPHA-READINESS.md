# Alpha readiness — Phase 4 and Phase 5 assessments

> Historical record from before the rename to **Altrum Browser**. The original
> Bowser names, paths and measurements identify the builds that were tested.

**Sections 1–4 are the Phase 4 assessment** of the Phase 4 binary
(`71ab9ae3…`) and are kept as written. **Section 5 is the current Phase 5
assessment** of the final `0.1.0-alpha.1` binary.

Assessment date (Phase 4 section): 2026-12-25. Scope: the working tree after
Phase 4 ("Security, Privacy Hardening, Performance and Everyday
Reliability"), built and tested in the development VM described in
[PERFORMANCE.md](PERFORMANCE.md#2-environment-and-method) (Debian
testing/unstable userland, 4 CPU cores, no GPU acceleration, nested Xephyr
X11 display without a window manager, WebKitGTK 2.54.5, GTK 3.24.49, Rust
1.100.1).

**Verdict in one paragraph.** Bowser is fit for a **limited, clearly labelled
alpha for X11 users who are comfortable with a keyboard-first browser and can
tolerate its known gaps**. This audit found no Critical and no High security
defect in the code reviewed and exercised, the local end-to-end suite passes,
and the artwork renderer is measurably cheaper than in Phase 3.1. It is **not
production-ready**: one security limitation is structural (embedded-frame
permission attribution, Medium), artwork still costs real CPU on
software-rendered machines, memory is dominated by WebKitGTK processes, the
platform surface beyond X11 was not exercised, there is no `LICENSE` file,
the hosted CI workflow has never run, and compatibility evidence covers a
small sample of public sites. Passing tests is not the same as being ready
for a general audience; the sections below say what was and was not checked.

## 1. Severity assessment

Severity key: **Critical** — compromise without user action; **High** —
serious compromise of user data or isolation under realistic preconditions;
**Medium** — security-relevant limitation with a narrow precondition, or an
incomplete defence; **Low** — hardening opportunity or normal browser
behaviour worth knowing. The security findings themselves are in
[SECURITY-AUDIT.md](SECURITY-AUDIT.md).

| Severity | Open items | Summary |
|---|---|---|
| Critical | 0 | None found. |
| High | 0 | None found. |
| Medium | 5 | Embedded-frame permission attribution; residual artwork CPU; narrow public-site evidence; process/release readiness (licence, CI); platform and accessibility coverage. |
| Low | 8 | Tab count unbounded; memory per tab; curated blocking lists rather than a full filter engine; GPC/DNT injected as page-visible signals only; clipboard permission not covered; certificate errors have no exception UI by design; manual RustSec scan rather than `cargo-audit`; session crash-recovery window of about 2 s and the non-atomic-by-nature items listed in LIMITATIONS. |

### Medium items in detail

1. **Embedded-frame permission attribution (security).** WebKitGTK's
   `permission-request` signal does not identify which frame asked, and no
   supported API exposes a reliable requester origin. Bowser therefore
   denies any request from a page that has (or had, at probe time) child
   frames, races the isolated-world probe against a 2 s deadline, re-checks
   the origin before acting, caps pending requests (16 per window, 4 prompts
   per tab) and denies storage-access requests explicitly. The residual
   window is between the probe answering "no frames" and the user answering
   the prompt on a page without frames that later gains one; prompt answers
   are still attributed to the tab's recorded origin. Closing this needs a
   better API from WebKitGTK, not a heuristic in Bowser. Verified cases and
   the reasoning are in [SECURITY-AUDIT.md](SECURITY-AUDIT.md#4-permission-attribution--the-central-finding).
2. **Artwork CPU on software rendering.** The default `balanced` preset
   costs a median of 22.95 % of one core across the 25 animated modes
   (range 17.98–34.64 %), 30.2 % less than the previous renderer by median
   and 29.2 % less by mean — the bottom edge of the 30–50 % goal. `torus`
   is almost unchanged in `balanced` (35.69 → 34.64 %, −2.9 %) because its
   cost is ray-marched maths rather than painting. `low_power` saves
   42–69 % at half resolution and at most 6 fps. Artwork stops when hidden,
   covered by an overlay, or with the window unmapped (24.6 % → 0.12 %).
   Figures and method: [PERFORMANCE.md](PERFORMANCE.md).
3. **Compatibility evidence is a small sample.** Ten public sites plus one
   failing host were checked by hand in one network environment
   ([COMPATIBILITY.md](COMPATIBILITY.md)); the automated suite uses local
   fixtures only. Sites behind logins, DRM, anti-bot checks, heavy WebGL or
   video were not tested, and a failure on such a site is not distinguishable
   from Bowser's own limits without investigation.
4. **Release readiness.** The tree has no `LICENSE` file while `Cargo.toml`
   declares `license = "MIT"`; adding one or changing the terms is the
   owner's decision. No Git repository, remote or GitHub project exists and
   `.github/workflows/ci.yml` has never run on a hosted runner, so the CI
   definition is unproven. Both are documented in
   [DEPENDENCIES.md](DEPENDENCIES.md#5-licensing-status) and the README.
5. **Platform and accessibility coverage.** Every automated and live check
   ran on X11. Wayland, real HiDPI monitors, multi-monitor placement,
   audio/video playback, native printing and screen-reader accessibility
   were not exercised. Bowser's terminal-style UI has visible focus styling
   and keyboard routes for its overlays, but no accessibility audit was
   performed; this should happen before an alpha is advertised as
   accessible.

## 2. What was verified for this assessment

| Area | Evidence | Result |
|---|---|---|
| Formatting, lint, unit tests | `cargo fmt --all -- --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test --locked` | clean; clean after moving two test-only constant assertions into `const { … }` blocks; **183 passed, 0 failed** (2.05 s) |
| Builds | `cargo build --locked`; `cargo build --release --locked` | both succeed; release binary sha256 `71ab9ae3…` |
| Embedded syntax | `node --check src/ui/assets/app.js`; `sh -n run.sh`; `bash -n tests/e2e/run.sh`; `bash -n tests/compat/smoke.sh`; `python3 -m py_compile tests/e2e/server.py` | all ok |
| End-to-end suite (release binary, local fixtures) | `tests/e2e/run.sh` | **362 passed, 0 failed** (44 Phase 4 checks). A first run had 6 failures, all in new Phase 4 checks; each was traced to a fixture or expectation error (a 60 ms probe gap, WebKitGTK's notification-request coalescing, Bowser's deliberate deny-on-close) and fixed without weakening an assertion. The release binary rebuilt after the last (test-only) source edit is byte-identical to the one the suite ran on. |
| Artwork CPU, default `balanced` | A/B on the same VM, 25 animated modes, [PERFORMANCE.md](PERFORMANCE.md#31-same-conditions-ab--default-preset-all-25-animated-modes) | median **−30.2 %**, mean **−29.2 %** (old median 32.88 % → new 22.95 % of one core); per mode −2.9 % (`torus`) to −44.2 % (`matrix`); 10/25 modes ≥ 30 %, 19/25 ≥ 25 % |
| Artwork CPU, `low_power` | 12 modes, [PERFORMANCE.md](PERFORMANCE.md#32-low-power-preset-current-release-binary) | median −55.7 %, mean −54.4 %, range −69.0…−41.9 % (6 fps cap, half resolution → pixelated look); low-power CPU median 14.57 % |
| Artwork stopping and resuming | [PERFORMANCE.md](PERFORMANCE.md#4-application-level-benchmarks-current-release-binary) | window hidden/covered 24.62 % → 0.12 % → 24.5 % after resuming; off/static 2.4–2.8 % |
| Application benchmarks | [PERFORMANCE.md](PERFORMANCE.md#4-application-level-benchmarks-current-release-binary) | startup median 148.7 ms (5 runs); idle with artwork off 2.4 % CPU / horizon 24.6 %; RSS ≈ 535–551 MB for one window plus ≈ 190–210 MB per rendered site tab; session restore of 6 tabs median 607.7 ms; 150 s run RSS flat (548.5 → 548.6 MB) |
| Public-site smoke check | [COMPATIBILITY.md](COMPATIBILITY.md) | final run: 10/10 sites rendered, error page correct for an unresolvable host; one earlier transient gnu.org failure during a host-side TLS stall, then normal loads on retry |
| Permission hardening | unit tests, 44 e2e checks, manual driver | pending caps and 2 s probe deadline (compile-time assertions + unit test); stalled page denied at the deadline; cross-origin frames, dynamically inserted/removed frames, navigation and tab close while pending all denied or withdrawn without a grant; flood: 7 denied at once by WebKitGTK coalescing + 1 prompt answered with Escape, nothing stored |
| Dependency advisories | manual RustSec match, [DEPENDENCIES.md](DEPENDENCIES.md#3-rustsec-advisory-check-manual-not-cargo-audit) | 0 vulnerability / 0 informational matches among 1,647 non-withdrawn advisories against 273 locked name/version pairs (not `cargo-audit`) |
| UI screenshots | `artifacts/phase4-*.png` (21 files) | settings, artwork performance controls, consent centre and categories, outbound log, permissions/cookies, content blocking, new-tab at balanced / low-power / custom, 10 public sites + error page |
| Not run | hosted CI, `cargo-audit`/`cargo-deny`, Wayland, HiDPI, multi-monitor, audio/video, printing, screen readers, clipboard prompts, crash dumps, multi-hour leak test, tracker blocking against live scripts | listed below and in [LIMITATIONS.md](LIMITATIONS.md) |

### Not verified here

- Hosted CI (`ci.yml` was syntax-checked only in the sense of being edited;
  neither job has run on a GitHub runner), `cargo-audit`/`cargo-deny` (not
  installed; replaced by a manual RustSec advisory match recorded in
  [DEPENDENCIES.md](DEPENDENCIES.md#3-rustsec-advisory-check-manual-not-cargo-audit)).
- Real-world malicious sites, anti-bot systems, DRM, video and WebGL-heavy
  sites; tracker blocking against live third-party scripts.
- WebKitGTK's own sandbox configuration and network-level attacks (DNS,
  MITM with a trusted certificate, proxies).
- Wayland, HiDPI, multi-monitor, audio/video output, printing, screen
  readers, clipboard permission prompts, real disk-full conditions, network
  process crashes, real desktop "open containing folder" behaviour, the
  native file-overwrite dialog, session clearing on SIGTERM, crash dumps and
  swap, heap growth over many hours, and the queue cap being reached through
  the UI (WebKitGTK coalesces notification requests; the cap is unit-tested).
- Separate timings for config load and history/bookmark search (the
  application benchmark covers startup, tab creation, tab switching, session
  restore and memory/CPU over time only).
- Third-party security review. This was a self-audit by the developer with
  automated checks and local fixtures.

## 3. What "not production-ready" means concretely

- **For a private alpha with technical testers** the tree is usable today
  on X11: browsing, tabs, history, bookmarks, downloads, find, zoom, session
  restore, private windows, permissions, consent controls and artwork all
  work and are covered by the suite.
- **For a public alpha** the missing `LICENSE` file and the unrun CI must be
  settled first, and the known limits should be published alongside the
  binary (the README already links to [LIMITATIONS.md](LIMITATIONS.md)).
- **For a wide or production release** the Medium items above need owners
  and plans: embedded-frame attribution (upstream-dependent), artwork cost
  on `torus` and software rendering, memory per tab, platform coverage and
  an accessibility audit, and a broader compatibility test pass.

## 4. Phase 5 recommendations (prioritised)

1. **Release engineering.** Decide the licence and add `LICENSE`; create the
   private repository and make the first commit only after that; run both CI
   jobs on a hosted runner and fix whatever only shows up there; add
   `cargo-audit` (and optionally `cargo-deny`) to CI so the manual RustSec
   scan is replaced by a maintained one; decide on binary packaging and how
   distro WebKitGTK security updates are tracked for users.
2. **Accessibility audit.** Keyboard traversal of every overlay and the
   settings page, focus visibility, contrast, screen-reader labelling of the
   custom-drawn chrome and internal pages, and reduced-motion behaviour
   under a live preference change.
3. **Platform coverage.** Run the suite and live checks on Wayland and a
   genuine HiDPI display; verify multi-monitor placement; test audio/video
   and printing at least once so the limitation list can shrink.
4. **Artwork performance, round two.** Optimise `torus` (the one mode that
   did not improve: reduce per-pixel SDF work, or render it at a lower
   internal rate and interpolate) and profile the remaining frame time with
   `perf`; consider doing the glyph work in a worker or caching full frames
   for slow-changing modes. Report on a GPU-accelerated machine separately.
5. **Memory and tab lifecycle.** Measure long-session behaviour with many
   tabs and decide whether to add an explicit "unload background tab"
   feature; today memory grows roughly 190–210 MB per loaded site tab.
6. **Permission attribution.** Track WebKitGTK for a requester-origin or
   frame-token API; when one exists, replace the frame-denial heuristic with
   direct attribution. Until then keep the current conservative posture.
7. **Tracking protection.** With the owner's licensing decision, build a
   versioned list pipeline for EasyList/EasyPrivacy (attribution, validation,
   last-known-good, explicit user-triggered updates) rather than bundling
   converted lists ad hoc; keep the curated lists as the offline default.
8. **Compatibility regression.** Grow the public-site smoke check into a
   repeatable script with recorded environments and add a few more
   representative sites (news, docs, interactive forms) so regressions
   between phases are visible.
9. **Reliability items from LIMITATIONS.md.** Revisit the Low items that are
   cheap to close (e.g. the per-tab memory curve, SIGTERM clearing, config
   load timing as a separate benchmark).
## 5. Phase 5 assessment (0.1.0-alpha.1)

Assessment date: 2026-12-25. Scope: the final working tree and release
binary `target/release/bowser`, version `0.1.0-alpha.1`, 4,995,816 bytes,
sha256 `2b2597d236b9fbfeebe93ad9175b3e4e126a9804dc6ed6d556cae4cf89101eec`,
on the same development VM as §1 (Debian testing, 4 cores, no GPU, nested
Xephyr X11, no window manager, no audio device). Evidence:
[SECURITY-AUDIT.md](SECURITY-AUDIT.md) §8, the Phase 5 record in
[VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md),
[PERFORMANCE.md](PERFORMANCE.md) §8, [COMPATIBILITY.md](COMPATIBILITY.md) §5,
[DEPENDENCIES.md](DEPENDENCIES.md) §7 and [REPOSITORY.md](REPOSITORY.md).

**Verdict in one paragraph.** Bowser is fit for a **private alpha**: a
small, explicitly invited group of X11 testers who accept the documented
limits. It is **not yet ready for a public experimental alpha**, because
the licence is unresolved, there is no repository and the hosted CI
workflow has never run, the Debian package has never been installed with
apt/dpkg on a real Mint/Ubuntu system, and Wayland, HiDPI, audio playback
and screen-reader use remain unverified. No Critical and no High security
defect is open. Five confirmed defects found in this phase (S1–S5) are
fixed and covered by tests; one Medium architectural limitation from the
permission model remains open and cannot be fixed inside Bowser with
WebKitGTK 2.54.5 (embedded-frame attribution). The final binary passes all
393 local end-to-end checks and rendered the ten public smoke-test sites.

### 5.1 Security findings in this phase

| # | Severity | Finding (before the fix) | Status | Evidence |
|---|---|---|---|---|
| S1 | Medium (local precondition) | Cached "always allow" decisions were trusted for the life of the window even if the store could not be read or another instance had revoked them | **Fixed.** Cache refreshed on every request; a failed read sets `permissions_verified = false`, stored decisions are not honoured, the request is denied with a notice, and normal behaviour resumes after a successful read | Unit test; `p5:` e2e checks with the database exclusively locked, and recovery afterwards |
| S2 | Medium | A permission request was bound only to tab id and origin, so a prompt could be answered for a document that had since been replaced by a same-origin navigation or reload | **Fixed.** `DocumentEpoch` per tab; tickets `{id, tab_id, document, origin}` checked on arrival, after the frame probe, at answer time and on every decision; stale requests are denied without a prompt and store nothing | Unit test; `p5:` e2e checks for in-flight same-origin navigation, immediate reload, and navigation while a prompt is visible |
| S3 | Low–Medium | Unknown permission classes were mapped to a generic `other` kind that could be stored as a lasting allow | **Fixed.** `other` removed; unknown classes are denied with a notice and never stored | Unit tests |
| S4 | Low (documentation and coverage) | Clipboard permission requests were documented as not existing in WebKitGTK; left unmapped they would now be denied as unknown | **Fixed.** The request class is recognised and handled as its own `clipboard` kind through the normal prompt/store path; earlier documentation claims corrected | Unit test; the UI prompt through `/clip.html` was not driven end to end (below) |
| S5 | Low | If saving a lasting decision failed, the decision was still applied in memory for the session | **Fixed.** The cache is not updated, the answer covers this request only, and a notice says the decision could not be saved | Unit test |

**Architectural limitation kept open — embedded-frame attribution
(Medium).** WebKitGTK 2.54.5 exposes no requester frame or origin on
permission requests (checked against the headers and GIR, SECURITY-AUDIT
§8.2). Bowser's rule: a request is attributed to the top-level origin only
when an isolated-world probe finds no child frame or embedded element and
the document epoch and origin are unchanged; otherwise it is denied. The
residual is a page with no frames at probe time that inserts one before
the prompt is answered; the grant stays scoped to that tab's origin and
document. The compatibility cost is that any page containing an iframe
cannot prompt for permissions in this alpha. Closing this needs an
upstream API; it is not a defect that was left unfixed.

### 5.2 Alpha gate status

| Gate | Status | Evidence or what is missing |
|---|---|---|
| No unresolved confirmed Critical / High | **Pass** | 0 Critical, 0 High; S1–S5 fixed and tested |
| No unexplained privilege-boundary failures | **Pass** | Privileged IPC, internal URLs, CSP, untrusted JS insertion, URL validation, downloads, private storage reviewed again (SECURITY-AUDIT §8.3); 393 e2e checks pass |
| Reliable sensitive permission lifecycle | **Pass for private alpha, with documented residual** | Fail-closed cache, document-bound tickets, unknown kinds denied; 27 `p5:` e2e checks. Residual: embedded-frame attribution (Medium). Not exercised: a real second window revoking while a prompt is open in the first, and the clipboard prompt through the page UI |
| Honest privacy disclosures | **Pass** | [PRIVACY-POLICY.md](PRIVACY-POLICY.md), [PRIVACY.md](PRIVACY.md), [LIMITATIONS.md](LIMITATIONS.md) and the release notes state what is stored and sent; no anonymity or "nothing leaves your device" claim |
| No undocumented collection | **Pass** | Optional sharing categories off; no telemetry endpoint; survey in [PRIVACY.md](PRIVACY.md) |
| Reproducible builds | **Partial** | `Cargo.lock` pinned, `SOURCE_DATE_EPOCH` used for package timestamps, binary/package/lock/source hashes recorded in `dist/build-metadata.txt`; no independent rebuild by another party, and the source-tree hash predates the final documentation edits |
| Functioning installation | **Partial** | `.deb` and tarball build, `SHA256SUMS` verifies, package contents/dependencies inspected, extracted binary runs from a fresh profile; a real `apt install` / removal was not performed |
| Licensing resolved | **Open — blocks public alpha** | No `LICENSE` file; `Cargo.toml` says MIT, package copyright says UNRESOLVED; owner decision R1 |
| Repository hygiene | **Prepared, not executed** | `.gitignore`, secret scan (2 synthetic test hits only), first-commit plan in [REPOSITORY.md](REPOSITORY.md); no `git init`, commit, remote or push |
| CI verified where authorised | **Open — never run** | Workflow covers fmt, clippy, unit tests, builds, syntax checks, e2e, packaging, checksums and `cargo audit`; no hosted run because no repository exists |
| Documented platform support | **Pass for honesty, narrow in scope** | [PLATFORMS.md](PLATFORMS.md): tested on Debian testing x86_64 under X11 (nested Xephyr); expected on Mint 22 / Ubuntu 24.04 / Debian 13 X11; Wayland, HiDPI, multi-monitor, audio, printing unverified |
| Accurate release notes and limitations | **Pass** | [ALPHA-RELEASE-NOTES.md](ALPHA-RELEASE-NOTES.md) and [LIMITATIONS.md](LIMITATIONS.md) carry the measured Phase 5 figures and correct the earlier memory and process-model statements |
| Security maintenance and reporting process | **Partial** | [SECURITY.md](../SECURITY.md) describes reporting and update expectations without invented contacts; no private reporting channel exists yet (R6); WebKitGTK security fixes come from the distribution |
| Acceptable alpha limitations | **Pass for private alpha** | The limits in §3 and [LIMITATIONS.md](LIMITATIONS.md) are disclosed: medium/low compatibility evidence, artwork CPU, WebKit-dominated memory, incomplete tracking protection, permissions denied on pages with embedded frames, accessibility unaudited with a screen reader |

### 5.3 What changed for testers since Phase 4

- Permission handling fails closed; requests are bound to a tab, document
  and origin; unknown permission classes and pages with embedded frames
  are denied.
- Privacy presets (Standard, Strict, Maximum, Custom) with the Standard
  defaults for new profiles; existing settings are never rewritten.
- Settings rebuilt with a category sidebar, search, and an expandable
  explanation next to each privacy switch; HTTPS-first no longer rewrites
  loopback, private or local-name addresses.
- Tracking protection was reviewed and documented
  ([TRACKING-PROTECTION.md](TRACKING-PROTECTION.md)); the bundled curated
  rule set is unchanged (100 rules in Standard, 118 in Strict); a
  third-party list integration is designed, not implemented.
- Torus and Aurora do less script work per frame with byte-identical
  output. Browser-level CPU: Torus −23 % at the fixed `quality` preset;
  Aurora's saving was below what this VM can resolve and no browser-level
  claim is made for it.
- Memory is now measured properly: about 292 MB PSS (548 MB RSS) for an
  empty window, +52 MB PSS per extra loaded site tab, ~302 MB PSS for a
  standalone private window, flat over a 120 s soak. Most of it is
  WebKitGTK.
- Version `0.1.0-alpha.1`; `.deb`, portable tarball, `SHA256SUMS`,
  `build-metadata.txt`; new install, platform, privacy-policy, security,
  contribution and release documents.

### 5.4 What a public experimental alpha still needs

1. **R1 licence.** Confirm MIT and add `LICENSE` (and the AppStream
   `project_license`); this alone blocks redistribution.
2. **R2–R4 repository identity and authorisation.** Choose maintainer
   identity and host, then authorise `git init`, commit, remote and push so
   the CI workflow can actually run and be fixed if it fails.
3. **R6 / R9 reporting channel and maintainer contact.** Replace the
   placeholder `maintainer@bowser.invalid` and name a private
   vulnerability-reporting route.
4. **Real installation test.** Install, launch and remove the `.deb` on
   Linux Mint 22 and Ubuntu 24.04 in clean virtual machines, with no Rust
   toolchain.
5. **Platform checks.** One session each under Wayland and at HiDPI, an
   audio/video playback check, and a screen-reader pass (Orca/AT-SPI) over
   Settings, including the sidebar and search box.
6. **R5 signing** (or an explicit decision that alpha packages stay
   unsigned with checksums only) and **R7** tracking-list licensing route.

## 6. Phase 5.1 assessment (0.1.0-alpha.1)

Assessment date: 2026-12-25 local time (final package build and end of
soak on 2026-12-26 UTC). Scope: the final candidate working tree and its
artifacts — release binary `target/release/bowser`, 5,009,896 bytes,
sha256 `b4f467db424f8a709d501eacff7170f13c1bc96cfb43df4f0c74d485898ed5de`;
Debian package `dist/bowser_0.1.0~alpha.1_amd64.deb`, sha256
`eee85aba…`; portable archive sha256 `8d71435e…` — on the same
development VM as §1 (Debian testing, 4 cores, no GPU, nested Xephyr X11,
no window manager, no audio device). Evidence: the Phase 5.1 record in
[VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md) (binary checksums,
194 unit tests, 435 e2e checks, every item labelled PASS/FAIL/BLOCKED/NOT
TESTED), [PERFORMANCE.md](PERFORMANCE.md) §9 (CPU matrix, 30-minute
soak), [INSTALL.md](INSTALL.md) (Mint 22.3 and Debian 13 installs),
[COMPATIBILITY.md](COMPATIBILITY.md) §6 (public-site classifications),
[PLATFORMS.md](PLATFORMS.md), [DEPENDENCIES.md](DEPENDENCIES.md) §8,
[SECURITY-AUDIT.md](SECURITY-AUDIT.md) §9, [PRIVACY.md](PRIVACY.md) §9,
[LICENSING.md](LICENSING.md) and [REPOSITORY.md](REPOSITORY.md).

**Verdict in one paragraph.** Within what this environment can verify,
Bowser is **technically ready for a public experimental alpha; owner
decisions are pending.** The four blockers confirmed at the start of
Phase 5.1 (Debian version ordering, hyperlink-auditing/privacy honesty,
preset inconsistency, clear-on-exit with several instances) are fixed on
the final candidate and covered by tests; the final binary passes 194
unit tests and 435 local end-to-end checks, builds reproducibly on this
host, packages byte-identically, completes an 18-cell artwork CPU matrix
and a 30-minute soak (one of 246 scripted actions timed out and is
recorded), installs, launches and renders a local page through `apt` on
Mint 22.3 and Debian 13, and renders ten public smoke-test sites. No
Critical or High security defect is open; the one Medium architectural
limitation (embedded-frame permission attribution) is unchanged and
documented, and the link-auditing/DNS-prefetch engine limit is now
disclosed instead of being claimed as disabled. A public alpha cannot
actually be published yet because the owner has not chosen a licence,
maintainer identity, host or signing arrangement, the tree is not a Git
repository, and the hosted CI and Ubuntu 24.04 installation have not been
verified — those are owner decisions and environment limits, not
unresolved engineering blockers, **provided the owner accepts the
limitations below in the release notes.** If the owner wants Ubuntu
installation and a hosted CI run demonstrated first, the verdict drops
back to "ready for private alpha" until they are done.

### 6.1 Confirmed defects and their resolution

| Blocker | What was wrong | Final state | Evidence |
|---|---|---|---|
| 2.1 Version ordering | The Debian package version `0.1.0-alpha.1` sorts before `0.1.0~alpha.1` and is not older than `0.1.0`, breaking upgrades | One version in `Cargo.toml`; `tools/debian-version.sh` emits `0.1.0~alpha.1`; ordering self-test and `dpkg --compare-versions` chain pass; the old form is shown failing the same check | VERIFICATION-HISTORY (Phase 5.1), "Debian version-ordering tests"; `dist/build-metadata.txt`, `.deb` control |
| 2.2 Link auditing / DNS prefetch | Settings claimed both were off while WebKitGTK 2.54.5 always audits links (a real `/ping` request was observed) and its DNS-prefetch setting is a no-op | Both switches removed; old keys warn and are dropped on the next save; Settings carries a read-only engine-limits note; no ping-blocking hack; policy docs updated | VERIFICATION-HISTORY (Phase 5.1); PRIVACY.md §9; PRIVACY-POLICY.md |
| 2.3 Preset consistency | Applying and loading presets used different logic; saved values could contradict the preset's name | Single `PrivacyPresetValues` table; contradictory value → `custom` with warning and values untouched; file never rewritten on load; explicit `custom` preserved; per-field patch → `custom`; blocking presets authoritative | VERIFICATION-HISTORY (Phase 5.1); unit and e2e tests |
| 2.4 Clear-on-exit, several instances | The first window closing cleared data while another window on the same profile was still open | `ExitCoordinator` (shared/exclusive locks, gate try-lock, pending marker, fail-safe keep-open on error, private windows excluded, files 0600); clear happens only when the last normal window closes and needs it | VERIFICATION-HISTORY (Phase 5.1); unit and e2e tests |

No new Critical, High or Medium security defect was found in Phase 5.1.
The Medium embedded-frame permission-attribution limitation from §5.1
stands (needs an upstream WebKitGTK API); the link-auditing residual is
Low and disclosed.

### 6.2 Alpha gate status

| Gate | Status | Evidence or what is missing |
|---|---|---|
| No unresolved confirmed Critical / High | **Pass** | 0 Critical, 0 High; security re-verification in [SECURITY-AUDIT.md](SECURITY-AUDIT.md) §9 (permissions, consent off, no telemetry) |
| Four Phase 5.1 blockers fixed and regression-tested | **Pass** | §6.1; 435 e2e checks, 194 unit tests, version self-test |
| Honest privacy and security disclosures | **Pass** | PRIVACY-POLICY, PRIVACY §9, LIMITATIONS, release notes now state the link-auditing/DNS-prefetch engine limit and the clear-on-exit "last normal window" rule |
| No undocumented collection | **Pass** | Optional sharing categories off by default; no telemetry endpoint; unchanged from Phase 5 |
| Single version, correct upgrade ordering | **Pass** | `0.1.0~alpha.1` chain verified; test upgrade to `0.1.0~alpha.2` installed over the candidate in the Mint rootfs |
| Functioning installation | **Pass for Mint 22.3 and Debian 13; not verified on Ubuntu 24.04** | `apt-get` install, launch and local-page render on both; full lifecycle on Mint; Ubuntu blocked by its base packages in the unprivileged test container |
| Build and package reproducibility | **Pass on this host** | Clean release rebuild byte-identical; repeated packaging byte-identical; not verified on another machine/toolchain |
| Performance and stability | **Pass with recorded caveat** | 18-cell CPU matrix complete; 30-minute soak: 245/246 actions, flat idle memory, clean exit; one navigation timeout not re-run |
| Licensing resolved | **Open — owner decision R1; blocks publication** | No `LICENSE`; `Cargo.toml` says MIT, copyright file says UNRESOLVED; options in [LICENSING.md](LICENSING.md) |
| Identity and maintainer contact | **Open — owner decisions R2, R9; blocks publication** | Maintainer string is a placeholder; no security-reporting route |
| Repository, hosted CI and release | **Prepared, not executed — owner decisions R3, R4, R5** | No Git repository, workflow never run, no signing key, no hosting |
| Documented platform limits | **Pass for honesty** | Mint/Debian installs verified; Ubuntu, Wayland, HiDPI, audio, screen readers and real hardware documented as unverified |
| Accurate release notes and limitations | **Pass** | [ALPHA-RELEASE-NOTES.md](ALPHA-RELEASE-NOTES.md) and [LIMITATIONS.md](LIMITATIONS.md) updated with Phase 5.1 figures |
| Acceptable alpha limitations | **Pass, owner to accept** | See §6.3; an experimental alpha with these disclosures is defensible, a "hardened" or "works everywhere" claim would not be |

### 6.3 Remaining limitations the owner should accept or close first

**Environment limits (could not be tested here, not defects):**

- **Ubuntu 24.04** package installation is unverified (test container base
  packages failed; Bowser's own postinst has no failing step, but that is
  not a substitute for a real install).
- **Hosted CI** has never run; its `audit` job and the Xvfb e2e job are
  unproven on hosted runners.
- **Wayland, HiDPI/fractional scaling, multi-monitor, real GPU, audio
  playback, printing, screen readers, real hardware / full VMs** are
  untested; package launch was verified only in isolated root filesystems
  under Xephyr without a window manager.
- **Real Phase 5 profile migration** was not exercised (no real profile
  was touched).
- **Public sites loaded from the installed package** were not tested (only
  the local fixture).

**Known product limits (documented, not blockers for an experimental
alpha):**

- Link auditing and DNS prefetching cannot be disabled (engine limit);
  embedded frames cannot request permissions (conservative attribution);
  pages with iframes are denied permission prompts.
- No tab discarding: memory grows with loaded tabs (roughly 50 MB PSS per
  extra small fixture tab in Phase 5; idle 30-minute soak was flat at
  about 438 MB PSS with six web processes and default config).
- Animated artwork costs 13–35 % of one core in software rendering
  (Low-power 12.9–19.3 %, Disabled/Static about 3 %).
- One scripted navigation out of 246 timed out in the 30-minute soak; the
  run was not repeated, so its cause is unknown.
- No DRM/Widevine, no Chromium-only APIs, no extensions, no sync.
- Curated tracking lists only; third-party list integration is designed,
  not built (depends on the licence route, R7).
- CPU matrix is single-round and the host was shared (load up to 1.01);
  differences under a few percentage points are not resolvable.

### 6.4 What the owner needs to do (R1–R9)

| # | Decision / action | Blocks |
|---|---|---|
| **R1** | Choose the licence (MIT, Apache-2.0, MPL-2.0 or GPL-3.0 — comparison in [LICENSING.md](LICENSING.md)), confirm `Cargo.toml` `license`, add `LICENSE`, replace `License: UNRESOLVED` in `packaging/copyright`, rebuild the package | Any public distribution |
| **R2** | Choose maintainer name and e-mail (replace `maintainer@bowser.invalid` and the commit identity) | Package metadata, first commit, `SECURITY.md` |
| **R3** | Choose the repository host and visibility | R4, hosted CI, issue tracker |
| **R4** | Authorise `git init`, first commit, remote and push (plan in [REPOSITORY.md](REPOSITORY.md)); then watch the CI run and fix whatever only shows up there | Hosted CI verification, public source |
| **R5** | Decide how releases are signed: generate an offline signing key and follow the process now documented in [REPOSITORY.md](REPOSITORY.md), or state that alpha builds are unsigned with checksums only | Trust story for downloads |
| **R6** | Name a private vulnerability-reporting channel and put it in `SECURITY.md` | Security reporting readiness |
| **R7** | Choose the licence route for third-party tracking lists (EasyList/EasyPrivacy) before any list pipeline is built | Future tracking-protection work |
| **R8** | Once R1–R3 are fixed, add AppStream metainfo (`project_license`, screenshot URLs, homepage) and validate it in CI | Software-centre presentation |
| **R9** | Publish a maintainer contact and decide whether the alpha is labelled experimental on the download page; accept or close the Ubuntu 24.04 and hosted-CI gaps before announcing widely | Public alpha announcement |

**Short owner-action checklist before announcing a public experimental
alpha:**

1. R1 licence text and metadata; rebuild packages so `copyright` is
   current.
2. R2/R9 identity, contact and reporting channel; R6 security route.
3. R3/R4 repository and first commit; let CI run, including `cargo audit`,
   and fix failures.
4. R5 signing decision (or explicit unsigned-with-checksums statement).
5. Either install the package once on a real Ubuntu 24.04 and Mint 22.x
   machine (and ideally Wayland + audio once), or state these as unverified
   in the announcement.
6. Publish `SHA256SUMS` / `build-metadata.txt` with the artifacts, tag the
   release, and attach the release notes.