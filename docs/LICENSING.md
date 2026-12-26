# Licensing — options and decision checklist

Status: **decision pending (owner)**. `Cargo.toml` declares
`license = "MIT"`, but there is no `LICENSE` file and
`packaging/copyright` says `License: UNRESOLVED`. No licence was chosen,
added or changed in Phase 5.1. This page compares the four candidate
licences the Phase 5.1 brief names, lists every place that has to agree once
the owner decides, and lists the identity information that is still missing.

This is engineering documentation, not legal advice. Read the authoritative
texts before deciding:

- MIT: <https://opensource.org/license/mit>
- Apache-2.0: <https://www.apache.org/licenses/LICENSE-2.0>
- MPL-2.0: <https://www.mozilla.org/en-US/MPL/2.0/> and its FAQ
  <https://www.mozilla.org/en-US/MPL/2.0/FAQ/>
- GPL-3.0: <https://www.gnu.org/licenses/gpl-3.0.html>
- Compatibility overviews: FSF
  <https://www.gnu.org/licenses/license-list.html>, Apache
  <https://www.apache.org/legal/resolved.html#category-a> and
  <https://www.apache.org/licenses/GPL-compatibility.html>
- SPDX identifiers: <https://spdx.org/licenses/>

## 1. Side-by-side comparison

| Question | MIT | Apache-2.0 | MPL-2.0 | GPL-3.0 |
| --- | --- | --- | --- | --- |
| SPDX identifier | `MIT` | `Apache-2.0` | `MPL-2.0` | `GPL-3.0-only` / `GPL-3.0-or-later` |
| Commercial reuse | Allowed, no fee, no royalty | Allowed, no fee, no royalty | Allowed, no fee, no royalty | Allowed (selling copies is permitted), but the freedoms cannot be withdrawn |
| Redistribution | Yes, with the copyright and permission notice | Yes, with the licence, a NOTICE file if one exists, and changes marked in modified files | Yes, with the licence and notices; source of the MPL-covered files must be available | Yes, under GPL-3.0 only, with the complete corresponding source |
| Closed-source derivatives | Allowed | Allowed | Allowed for the larger work, **not** for the MPL-covered files | Not allowed for a derivative work |
| Contributions | No licence terms attach automatically; each contributor licenses their work | §5: contributions are under Apache-2.0 unless stated otherwise | §5: changes to covered files are MPL-2.0; a contributor may put *new* files under another licence | Received under GPL-3.0; the project stays GPL-3.0 |
| Modified source files | No duty to publish | Must state that files were changed; no duty to publish | **Must be made available in source form under MPL-2.0 when distributed**, including inside binaries | Any distributed modified version must be GPL-3.0 with corresponding source |
| Attribution | Keep the copyright + permission notice | Keep copyright, licence and NOTICE; mark modified files | Keep notices; modified files stay MPL and their source is offered | Keep copyright and licence notices; ship licence text and source |
| Patent grant | None express (silence) | Express grant; terminates if you sue over patents in the work | Express grant; terminates on patent suit | Express grant; cannot impose further restrictions |
| Third-party filter lists (EasyList family: GPL-3.0-or-later *or* CC BY-SA 3.0-or-later) | A permissive licence does **not** let the project strip the list's own GPLv3/CC BY-SA terms; a bundled, converted list needs its own compliant route | Same: the list stays under its own licence; NOTICE/attribution must be handled | Compatible with GPLv3 as a secondary licence only if the MPL files are not marked "Incompatible With Secondary Licenses"; CC BY-SA data still carries share-alike on the data | Easiest fit for the GPLv3 arm; CC BY-SA attribution/share-alike still applies to the list data |
| Long-term maintenance | Lowest overhead; very broad adoption | Low overhead plus NOTICE and change-marking discipline; not GPLv2-compatible | Moderate: covered files must stay open and marked; a downstream may combine them with proprietary code | Highest obligations: source availability, installation information for "User Products" (§6), no extra restrictions; some companies will not adopt it |

Notes behind the table:

- **MIT** is a short permissive licence: use, copy, modify, merge, publish,
  distribute, sublicense and sell, provided the copyright and permission
  notice are kept. It says nothing about patents, so it gives no express
  patent licence. It is compatible with GPL-3.0 (a GPLv3 project may include
  MIT code).
- **Apache-2.0** is permissive like MIT but adds an express patent grant
  (§3), a termination trigger if the user sues over patents (§3), a NOTICE
  file that redistributors must pass on (§4d), and a requirement to state
  changes in modified files (§4b). It is compatible with GPL-3.0 but **not**
  with GPL-2.0-only. It requires including a copy of the licence and keeping
  notices.
- **MPL-2.0** is a *file-level* (weak) copyleft. If a covered file is
  modified and distributed, its source must be made available under
  MPL-2.0 (§3.1), including when it is inside a larger executable. Files may
  be combined with proprietary code in a "Larger Work" distributed under
  other terms (§3.3). It has an express patent grant (§2.1b) and does not
  grant trademark rights (§2.3). §5.1 sets the default for contributions.
  MPL-2.0 is compatible with GPL-3.0, LGPL-3.0 and AGPL-3.0 as "Secondary
  Licenses" unless the file carries the "Incompatible With Secondary
  Licenses" notice (§1.12, Exhibit B).
- **GPL-3.0** is a strong copyleft: a work based on the GPL code may only be
  distributed under GPL-3.0, with the complete corresponding source (§6) and
  — for consumer "User Products" — installation information so the user can
  install a modified version (§6, the anti-tivoization clause). It has a
  patent grant (§11) and forbids further restrictions (§10). Selling copies
  is allowed; keeping derivatives closed is not.

## 2. Where MPL-2.0 fits

MPL-2.0 is the middle option the brief asks to evaluate. It matches an
owner preference that "modifications to covered files stay publicly
available when distributed" while letting someone link Altrum's files with
proprietary code:

- **What it would require of Altrum:** each modified covered file needs a
  way to obtain its source under MPL-2.0 when a binary is distributed —
  publishing the repository, a source offer in the release, or a matching
  source archive next to the package — plus keeping the Exhibit A notice in
  the files. The Altrum package already ships a source tarball next to the
  `.deb`, and `dist/SHA256SUMS` ties them together, so the practical
  burden is small. New files could stay MPL-2.0 by default.
- **What it would allow:** a company or individual could combine Altrum's
  files with proprietary code in a product and keep that other code closed,
  as long as the Altrum files themselves stay MPL-2.0 and their source is
  available.
- **What it would not allow:** shipping an improved *Altrum* with the
  improvements hidden. Anyone distributing a modified Altrum must publish
  the modified files.
- **Watch-outs:** the EasyList/EasyPrivacy route ([TRACKING-PROTECTION.md](TRACKING-PROTECTION.md)
  §2.1, §6) is GPLv3-or-later or CC BY-SA 3.0-or-later, not MPL; combining
  would rely on the Secondary Licenses mechanism or the CC BY-SA route, so
  that integration needs a fresh look under whichever licence is chosen.
  It also does not remove the need to audit the crates' own licences
  ([DEPENDENCIES.md](DEPENDENCIES.md) §5).
- **Bottom line:** MPL-2.0 is a reasonable candidate if the owner wants
  file-level openness of Altrum itself without forcing downstream products
  to be open. It is more paper-work than MIT or Apache-2.0 and does not
  satisfy an "everything must stay free" goal the way GPL-3.0 does. The
  choice is the owner's; Altrum has not been relicensed or switched in any
  metadata.

## 3. Consistency checklist — everywhere the licence must agree

Once the owner picks one licence, these places must all say the same SPDX
identifier, the same holder and the same text. Current state is from the
final Phase 5.1 source tree.

| # | Location | Current state | Needed after the decision |
| --- | --- | --- | --- |
| L1 | `Cargo.toml` | `license = "MIT"`; no `authors`, `repository`, `homepage` | Set `license` to the chosen SPDX expression (e.g. `MPL-2.0`); add `repository`/`homepage` when they exist; for a non-SPDX text use `license-file` |
| L2 | `LICENSE` (repository root) | **Absent** | Add the full chosen licence text; for MPL-2.0 also follow the Exhibit A notice for covered files; for Apache-2.0 decide whether a `NOTICE` file is needed |
| L3 | `README.md` → "Licence" | "No licence file has been published yet…" | Name the chosen licence, link `LICENSE`, state the copyright holder |
| L4 | `CONTRIBUTING.md` → "Licence" | describes the unsettled state | State the contribution terms: inbound = outbound; if a DCO/sign-off or CLA is wanted, say so; for MPL-2.0 or GPL-3.0 state it explicitly |
| L5 | `packaging/copyright` (Debian machine-readable copyright) | `License: UNRESOLVED` paragraphs and a note that no rights are granted | Replace both `License:` paragraphs with the real licence short name + text (or a pointer to `/usr/share/common-licenses/…` for GPL/Apache where applicable), real `Copyright:` holder, real `Comment:`; keep the `Files: packaging/icons/*` paragraph consistent |
| L6 | AppStream metainfo (`packaging/*.metainfo.xml`, not yet created) | omitted | Add `project_license` (SPDX), `developer_name`, `url`; it is installed to `/usr/share/metainfo/` and listed in `build-package.sh` once it exists |
| L7 | Release notes and changelog (`docs/ALPHA-RELEASE-NOTES.md`, `CHANGELOG.md`, root `CHANGELOG.md`) | none mention a licence in effect | Release notes state the licence the artifacts are under; do not tag a release before `LICENSE` exists |
| L8 | Third-party notices (`docs/DEPENDENCIES.md` §5, `docs/ARTWORK-REFERENCES.md`, a future `THIRD-PARTY-NOTICES`/`NOTICE`, `docs/TRACKING-PROTECTION.md` §6) | no notices file; crate licences not audited; artwork references recorded; EasyList route undecided | Add the required third-party notices for bundled code (SQLite is public domain, the crates, fonts if any) and for any approved filter list; document the filter-list licence route |
| L9 | `docs/REPOSITORY.md` R1/R8/R9 and `docs/ALPHA-READINESS.md` owner decisions | listed as pending | Mark done with the decision date |
| L10 | `packaging/altrum.desktop` | no licence field (correct) | nothing to change |
| L11 | In-app About page | shows version and engine versions, no licence line | optional: show the licence name and holder once decided |

## 4. Identity and contact information still missing

These are needed for the licence, the Debian control file, AppStream and
`SECURITY.md`. None may be invented; placeholders stay visibly marked until
the owner supplies them.

| Item | Where it is used | Current placeholder / state |
| --- | --- | --- |
| Copyright holder (person or legal entity, with year) | `LICENSE`, `packaging/copyright`, README | "2026 Altrum contributors" in `packaging/copyright` (generic, owner has not named a holder) |
| Maintainer name and e-mail | Debian `Maintainer:`, AppStream `developer_name`, `Cargo.toml` `authors` | `Altrum project (no published maintainer address yet) <maintainer@altrum.invalid>` in the control file — `.invalid` is a reserved, non-routable domain, deliberately |
| Public contact address (bug reports, general questions) | README, CONTRIBUTING, SECURITY, AppStream `url`, `Cargo.toml` `repository` | none; no repository or issue tracker exists |
| Private security-reporting channel | `SECURITY.md` "Reporting a vulnerability" | none published; the file says so and points to the source of the build |
| Repository URL and release host | `Cargo.toml`, AppStream, README, release notes | none; no remote configured |

`SECURITY.md` currently gives no address on purpose; when the owner has a
private channel (repository security advisories, a dedicated mailbox, or a
hosted form), replace the "no published private security contact yet"
paragraph with it and add the expected response time.
