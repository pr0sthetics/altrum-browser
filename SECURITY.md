# Security policy

Bowser is an experimental alpha browser. This file says how security
problems should be reported, what is in scope, and how fixes and engine
updates are handled. It deliberately contains no contact address or response
time that does not exist yet.

## Supported versions

| Version | Status |
| --- | --- |
| 0.1.0-alpha.1 | current alpha; fixes, if any, go into the next alpha release only |
| anything older | unsupported |

There are no long-term-support branches and no backports. Every release is
built from one source tree, and the checksums published next to the packages
(`SHA256SUMS`, `build-metadata.txt`) identify the binaries.

## Reporting a vulnerability

**There is no published private security contact yet.** The project has no
public repository, issue tracker, advisory feed or security e-mail address.
Until the owner publishes one, there is no official confidential channel.

- If you received this build from a person or organisation, report the
  problem to them directly and privately.
- Do not post details of a suspected vulnerability in a public place before a
  fix is available.
- Once a repository exists, the intended route is a private vulnerability
  report through that repository's security advisory feature; this file will
  be updated with the exact route at that point.

Useful information in a report: the Bowser version (About page) and package
checksum, your distribution and WebKitGTK/GTK versions (`pkg-config
--modversion webkit2gtk-4.1 gtk+-3.0`), what you did, what happened, and
whether the problem reproduces with local test pages only. Never include
passwords, cookies or personal browsing data.

There is no bug bounty and no service-level promise. This is a
single-maintainer alpha; reports are handled on a best-effort basis.

## What is in scope

Bowser's own code, for example:

- the boundary between the privileged internal page (`browser://`) and
  website content, privileged IPC commands, and internal URL validation;
- website permission prompts, stored permission decisions, and how a request
  is tied to its tab, document and origin;
- downloads, file naming, temporary files, exported data, and the handling of
  the config, session, bookmark-import and database files (including corrupt
  or hostile input);
- private windows and what they store;
- the local fixture server and other test/helper tools in this repository.

## What is outside Bowser's control

- **WebKitGTK, JavaScriptCore, GTK, libsoup and other system libraries.**
  Bowser does not bundle the web engine: it uses the WebKitGTK 4.1 installed
  on your system, so engine security fixes arrive through your distribution's
  normal package updates. Report engine bugs to the WebKit project and your
  distribution, not to Bowser. `docs/DEPENDENCIES.md` explains how Bowser
  depends on the system stack.
- **Websites.** Problems in a site's own security are for that site.
- **Third-party filter lists.** None are bundled or downloaded in this
  alpha.

## How a security fix is handled

1. The report is reproduced on a current build using local fixtures where
   possible; the same steps are kept as a regression test.
2. The fix is made in the smallest scope that closes the problem, with a test
   that fails before and passes after. If the problem is architectural (for
   example, something WebKitGTK does not expose), it is written up in
   `docs/LIMITATIONS.md` and the affected feature fails closed or is
   restricted instead of pretending to be safe.
3. `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features
   -- -D warnings`, `cargo test --locked`, the release build and the
   end-to-end suite are run locally. The hosted CI workflow
   (`.github/workflows/ci.yml`) has not yet been executed on a hosted runner.
4. A new alpha version is built with the packaging script, the checksums and
   build metadata are recorded, and the release notes say plainly what
   changed and what remains open.
5. Dependency advisories: `cargo-audit` and `cargo-deny` are not installed in
   the build environment, so the dependency list was checked manually against
   the RustSec advisory database (see `docs/DEPENDENCIES.md`). The CI
   workflow includes a dependency-audit step that is unverified until it runs
   on a hosted runner. Any advisory affecting a direct or transitive
   dependency is handled by updating the dependency and re-running every
   check above.

## Known security limits of this alpha

These are documented, not secrets: the alpha has no sandbox of its own
around the UI process, all site tabs share one WebKit web process, embedded
frames are handled conservatively for permission requests because WebKitGTK
does not expose frame attribution for most request types, and there is no
third-party security review. See `docs/SECURITY-AUDIT.md` for the trust
model and the full findings list, `docs/LIMITATIONS.md` for the limitations
register, and `docs/ALPHA-READINESS.md` for the gate-by-gate assessment.
