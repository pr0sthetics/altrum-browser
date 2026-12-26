# Repository, version control and release hygiene

Bowser now has a private GitHub repository at `pr0sthetics/bowser` with
`main` as the default branch. The Phase 5.1 inventory and checklist below
describe the pre-import state. Build products and personal data stay local.
Use `tools/build-release.sh` for distributable builds. It remaps Rust
source paths before compilation. The packaging script checks for residual
Cargo or Rust source paths from a home directory.

## .gitignore

`.gitignore` covers, with comments explaining each group:

| Group | Examples |
| --- | --- |
| Build output | `/target/`, `/dist/`, `*.rs.bk`, `Cargo.lock.bak` |
| User content and captures | `/uploads/`, `/recordings/`, `/screenshots-local/`, `*.xwd`, `*.cast` |
| Temporary files | `*.log`, `*.tmp`, `*.swp`, `*~`, `.DS_Store`, `/tmp/` |
| Profiles and databases | `/.config/`, `/.local/`, `/.cache/`, `/profiles/`, `/webkit/`, `*.db`, `*.db-*`, `*.db.invalid*`, `*-journal`, `*-wal`, `*-shm`, `*.sqlite*`, `/session.json*`, `/diagnostics/`, `/exports/` |
| Crash and capture files | `*.har`, `*.dmp`, `*.core`, `core`, `crashdump*`, `*.network-request`, `*.network-response` |
| Secrets | `.env*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.jks`, `*.keystore`, `credentials*.json`, `secrets*.json`, `*token*.txt`, `.netrc`, `.ssh/`, `.gnupg/`, `.npmrc`, `.cargo/credentials*`, `.aws/`, `.azure/`, `.kube/` |
| Editors and local assistant tooling | `.idea/`, `.vscode/`, `*.code-workspace`, `.claude/`, `.opencode/`, `.agent/`, `.agents/`, `.codex/`, `.gemini/`, `.aider*`, `.cursor/`, `.continue/`, `.windsurf/`, `.roo/`, `.junie/`, `.qwen/`, `.goose/`, `.amazonq/`, `*.local.json` |
| Python caches | `__pycache__/`, `*.py[cod]`, `.pytest_cache/` |

`dist/` (packages and checksums) is ignored on purpose: releases are built
from a tagged source tree rather than committed as binaries. The
`artifacts/` screenshots and the icons under `packaging/icons/` are source
material referenced by the documentation and are meant to be committed.

## What a first commit would contain

Excluding `target/`, `uploads/`, `dist/` and Python caches, the working
tree holds **118 files, about 10.8 MiB** (11.33 MB). Phase 5 counted 105
files (9.8 MiB); Phase 5.1 adds `docs/LICENSING.md`,
`tools/debian-version.sh`, `tools/stability_bench.py`, ten files under
`artifacts/` (eight screenshots, `phase5.1-cpu.json` and
`phase5.1-stability.json`) and no new source files.

| Path | Files | Notes |
| --- | --- | --- |
| `src/` | 28 | Rust sources, embedded `app.js` / `app.css` / HTML chrome, `default.toml` (no new files in Phase 5.1) |
| `tests/` | 3 | `compat/smoke.sh` (manual public-site check), `e2e/run.sh`, `e2e/server.py` |
| `tools/` | 4 | `memory_bench.py`, `stability_bench.py`, `build-package.sh`, `debian-version.sh` |
| `packaging/` | 6 | desktop entry, copyright, three icon PNGs, `make_icons.py` |
| `docs/` | 18 | design, privacy, security, licensing, performance, platform, install and release documents |
| `artifacts/` | 49 | screenshots and measured data referenced by the docs (8.5 MiB); Phase 5.1 adds eight screenshots, `phase5.1-cpu.json` and `phase5.1-stability.json` |
| `.github/` | 1 | `workflows/ci.yml` (Phase 5.1 adds a top-level `permissions: contents: read`) |
| top level | 9 | `Cargo.toml`, `Cargo.lock`, `run.sh`, `rust-toolchain.toml`, `.gitignore`, `README.md`, `CHANGELOG.md`, `SECURITY.md`, `CONTRIBUTING.md` |

**Present in the working tree but excluded from a commit:** `uploads/`
(one 39 MB personal screen recording), `target/` (Rust build output),
`dist/` (packages), `tools/__pycache__`, `tests/e2e/__pycache__`,
`packaging/__pycache__`. None of the ignored paths was deleted or modified.

## Secret scan

Before a commit, the tree was scanned with a pattern list covering private-key
blocks, AWS access key ids, GitHub/Slack/OpenAI-style/Google/npm tokens,
JWTs and URLs with embedded credentials. The scan read text files under the
repository excluding `target/`, `uploads/`, `artifacts/`, `dist/` and
caches (66 files). It prints file names and pattern names only, never matched
text.

Result: **2 hits, both synthetic test fixtures in Rust unit tests** —
`src/privacy/mod.rs` uses a `browser://` URL with a user-name/password
authority to assert that credentials in internal URLs are rejected, and
`src/store/mod.rs` checks that a bookmark URL containing credentials is
stored with the credentials
stripped. Neither is a real credential. No other hit. This is a pattern scan,
not a guarantee; the owner should still review the staged file list.

## Clean initial-commit plan (not executed)

1. **Owner decisions first** (see below): licence text, the identity to use
   for the commit author, repository name and hosting, and visibility.
2. Make sure `tools/build-package.sh` has not left `dist/` staged (it is
   ignored anyway), and that no profile was created inside the repository.
3. `git init -b main`
4. `git config user.name "…"` and `git config user.email "…"` locally.
5. `git add -A` then review `git status --short` and
   `git ls-files | wc -l` (expect the file list above, no `uploads/`,
   `target/`, `dist/`, `*.db`, `*.log`, `__pycache__`), and re-run the
   secret scan on `git ls-files`.
6. Commit with a message such as `Bowser 0.1.0-alpha.1` and a short body
   listing the Phase 5 scope (security hardening, privacy presets, settings
   rebuild, packaging and docs).
7. Only with explicit owner authorisation: add the remote, push `main`, and
   optionally tag `v0.1.0-alpha.1`. Never change repository visibility or
   publish packages, release notes or binaries without a separate approval.
8. After the first hosted CI run, replace the "has not run on a hosted
   runner" notes in `README.md`, `CONTRIBUTING.md`, `SECURITY.md`,
   `docs/VERIFICATION-HISTORY.md` and `.github/workflows/ci.yml` with the
   actual result.

## What still needs the owner

| # | Decision | Current state |
| --- | --- | --- |
| R1 | Licence: confirm MIT and add `LICENSE`, or choose another | `Cargo.toml` says `license = "MIT"`; no `LICENSE` file; `packaging/copyright` says UNRESOLVED. **Blocks public distribution.** |
| R2 | Copyright holder name and commit author identity/e-mail | not chosen; the package Maintainer field is a placeholder (`maintainer@bowser.invalid`) |
| R3 | Repository host, name and visibility | none created |
| R4 | Authorisation to `git init`, commit, add a remote and push | not requested in a form the owner has answered; nothing done |
| R5 | Whether to sign releases or publish a key / checksums through a trusted channel | unsigned packages, `SHA256SUMS` only |
| R6 | Private security-reporting channel (repository advisories, e-mail, …) | none; `SECURITY.md` says so |
| R7 | Third-party tracking list integration and its licence route (see `docs/TRACKING-PROTECTION.md` §6, decisions D1–D9) | not integrated; design only |
| R8 | AppStream metainfo (`project_license`) | omitted until R1 |
| R9 | Whether the Maintainer e-mail and AppStream description should name a real person/organisation | placeholder |

## Release signing process (prepared, not executed)

**Status: no signing key exists, no artifact is signed, and no key or
fingerprint has been published.** `dist/SHA256SUMS` proves only that a file
matches the checksum next to it (integrity against corruption); it says
nothing about who built it. Until the owner approves a signing identity,
release files are unsigned and must be described that way. This section is
the process to follow once that approval exists.

1. **Choose the identity and method (owner).** Realistic options, in order
   of effort:
   - a dedicated OpenPGP release key (offline master key, signing subkey
     with a 1–2 year expiry), detached ASCII-armored signature over
     `SHA256SUMS` → `SHA256SUMS.asc`;
   - `minisign`/`signify` with the same structure, simpler tooling;
   - keyless build-provenance attestation from the hosted CI
     (`actions/attest-build-provenance`, OIDC, no long-lived key) — only
     meaningful once the workflow actually runs on the owner's repository;
   - a combination: key signature over `SHA256SUMS` plus a CI attestation.
2. **Generate and protect the key.** Generate on an offline machine or a
   hardware token; never store the private key in this repository, in CI
   secrets that pull requests can reach, or in chat. Keep a revocation
   certificate offline. Publish the public key and its full fingerprint in
   the repository (e.g. `docs/RELEASE-KEY.md` or a `KEYS` file) and link
   it from the README and release notes.
3. **Tag the source.** After the source freeze, create a signed annotated
   tag `v<version>` (for this release `v0.1.0-alpha.1`) on the commit
   that will be built. The tag is the answer to "which source revision is
   this release?" — today `build-metadata.txt` records
   `vcs_revision: none (workspace is not a git repository)` and identifies
   the snapshot only by `binary_inputs_sha256` / `package_inputs_sha256`.
4. **Build from that tag** in the hosted `package` job, or by a maintainer
   from a clean checkout of the tag following the commands in the workflow;
   record the CI run URL (or the local command and `SOURCE_DATE_EPOCH`) in
   the release notes.
5. **Sign and verify.**
   ```sh
   # after tools/build-package.sh produced dist/
   ( cd dist && gpg --armor --detach-sign --output SHA256SUMS.asc SHA256SUMS )
   ( cd dist && gpg --verify SHA256SUMS.asc SHA256SUMS && sha256sum -c SHA256SUMS )
   ```
6. **Publish together:** the `.deb`, the `.tar.gz`, `SHA256SUMS`,
   `SHA256SUMS.asc`, `build-metadata.txt`, the public key / fingerprint,
   and release notes stating the supported distributions, the runtime
   dependencies and that the packages are unsigned or which key signed
   them. Nothing is published without explicit owner approval.
7. **User verification instructions** to put in the release notes:
   `gpg --import bowser-release-key.asc`, check the fingerprint out of band,
   `gpg --verify SHA256SUMS.asc SHA256SUMS`, then `sha256sum -c SHA256SUMS`.
8. **Rotation and revocation.** New key signed by the old one before the
   subkey expires; a revoked key and the reason are published in the same
   place as the fingerprint; release notes name the key rotation.

Two properties are separate and should be reported separately:

- **Reproducible packaging** — `tools/build-package.sh` run twice on the
  same executable produces byte-identical `.deb`, `.tar.gz`,
  `SHA256SUMS` and `build-metadata.txt` (fixed `SOURCE_DATE_EPOCH`,
  sorted tar, `gzip -n`, fixed owners and permissions). The CI `package`
  job checks this.
- **Reproducible compilation** — building the same source revision twice on
  the same toolchain produces the same executable. This is a property of
  rustc/cargo and the build environment, not of the packaging script; it is
  checked separately by rebuilding the release binary and comparing SHA-256
  and size (results for this candidate are in
  [VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md)).

## Phase 5.1 hygiene state

- **Still no Git repository.** No `git init`, commit, remote, push, upload,
  release or visibility change was performed in Phase 5.1; every `git`
  command in this phase was read-only or a check for an existing repository.
- **No `LICENSE` file added.** `Cargo.toml` still says `license = "MIT"`,
  `packaging/copyright` says `License: UNRESOLVED`, the control file keeps
  the `maintainer@bowser.invalid` placeholder. [LICENSING.md](LICENSING.md)
  now holds the comparison and the consistency checklist.
- **New files intended for the first commit in Phase 5.1:**
  `docs/LICENSING.md`, `tools/debian-version.sh`, `tools/stability_bench.py`,
  `artifacts/phase5.1-stability.json`, and the Phase 5.1 screenshots
  `artifacts/phase5.1-*.png`. The Phase 5.1 CPU and stability reports were sanitized before import to replace
  absolute executable paths with a relative path. The screenshots and JSON were
  reviewed for personal information: they show public sites
  (en.wikipedia.org, github.com, html.duckduckgo.com), Bowser's own pages,
  a local `127.0.0.1` fixture, or the isolated root filesystem, and no
  home-directory path, e-mail address, token or profile content other than
  the visible page text.
- **Not in the tree and not committed:** `target/`, `dist/`, `uploads/`
  (the 39 MB personal recording that was already ignored), `__pycache__`
  files, the root filesystem images under `~/.cache/p51-rootfs` (outside
  the repository) and scratch benchmark profiles under `/tmp/opencode`.
- **Extracted packages and scratch logs** used for Phase 5.1 live under
  `/tmp/opencode/` (logs, benchmark profiles, the repacked upgrade test
  package) and `~/.cache/p51-rootfs/` (Mint, Debian, Ubuntu root
  filesystems); none of them is inside the repository or in `dist/`.

