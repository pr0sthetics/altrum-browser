# Tracking protection — current state and list evaluation

Phase 4 asked two things: evaluate reputable filter lists (EasyList,
EasyPrivacy) for licensing, compatibility, coverage, false positives,
overhead and updates; and integrate them only if licences and attribution
are settled and the engine can use them faithfully. This document records
what was measured, what Altrum ships today, and why no third-party list is
bundled.

**Phase 5 status (2026-12-25): nothing has changed in what ships.** Altrum
still applies only its locally authored curated rules; no EasyList or
EasyPrivacy data is bundled, downloaded, parsed or converted at runtime, and
the list licence question is still an open owner decision (there is no
`LICENSE` file in the repository). Section 6 is the concrete integration
design an implementation would have to follow and the exact owner decisions
that block it; section 7 records why automatic tracking-parameter removal is
not implemented. No blocked-request counts are claimed anywhere, because
WebKitGTK does not report them.

## 1. What Altrum ships today

Tracking protection is implemented in `src/blocking.rs` as **locally authored
curated host lists bundled with the binary**, compiled at runtime into
WebKitGTK's native content-blocker JSON and applied to site views through
`WebKitUserContentFilterStore`. There is no list download and no automatic
update: the rules ship with each Altrum release, and the settings page says
so.

| Category | Hosts | Path rules | Standard | Strict |
| --- | --- | --- | --- | --- |
| Analytics and trackers | 38 | 0 | yes | yes |
| Advertising | 41 | 0 | yes | yes |
| Telemetry and beacons | 21 | 0 | yes | yes |
| Social widgets | 13 | 5 | no | yes |

- **Standard** = trackers + ads + telemetry = **100 rules** (the default).
- **Strict** = all four categories = **118 rules**.
- **Custom** = four independent switches (`block_trackers`, `block_ads`,
  `block_telemetry`, `block_social`).
- **Per-site exceptions**: up to 256 host names (normalised; a bare domain
  exempts its subdomains), edited in Settings → Content blocking. An
  exception disables blocking on that site only.
- **Rule shape**: whole-host blocks (`^https?://([^/]+[.])?host[:/]`) and a
  few path-prefix blocks for hosts that also serve first-party content
  (for example `facebook.com/tr`, `google.com/js/plusone`). Blocking applies
  to all resource types WebKitGTK matches for `block` rules.
- **Honest limits shown in the UI**: WebKitGTK does not report how many
  requests it blocked, so Altrum never displays a blocked count
  (`blocked_count_available: false`). The status note says these are curated
  host lists, not a comprehensive filter list, with no list download or
  automatic update.

This is a starter set. It catches well-known analytics, ad, telemetry and
social endpoints by host; it does not attempt to cover every tracker, it has
no cosmetic filtering (no element hiding), no scriptlets, no URL-parameter
stripping, and no protection against first-party or CNAME-cloaked tracking.
Anyone who needs aggressive filtering will notice the difference from
EasyList/EasyPrivacy-based blockers, and the UI says why.

## 2. EasyList and EasyPrivacy — evaluation

Both lists were downloaded on 2026-12-25 19:15 UTC from
`https://easylist.to/easylist/easylist.txt` and
`https://easylist.to/easylist/easyprivacy.txt` and analysed with a small
local parser. Numbers below are from that snapshot; lists change daily.

| | EasyList | EasyPrivacy |
| --- | --- | --- |
| Version | 202612251904 | 202612251914 |
| Size / lines | 2,234,206 bytes / 85,574 lines | 1,535,242 bytes / 57,994 lines |
| SHA-256 (first 16 hex) | `a7fa8491a0ede822` | `cb273de0aa1be317` |
| Network block filters | 59,566 | 56,292 |
| Network exception filters (`@@`) | 754 | 866 |
| Cosmetic filters (`##`, `#@#`, …) | 24,976 | 53 |
| Filters using a regex literal `/…/` | 23 | 7 |
| Filters with alternation `\|` in the pattern | 9 | 1 |
| Filters using shorthand classes (`\d`, `\w`, …) | 4 | 0 |
| Filters with `*` or `^` in the pattern | 57,060 | 49,092 |

Frequent options on network filters: EasyList — `popup` 2,767, `third-party`
2,169, `domain` 557, `script` 623, `image` 296, `xmlhttprequest` 178,
`subdocument` 159, `stylesheet` 58, `document` 566, `csp` 3, `generichide`
167. EasyPrivacy — `third-party` 4,327, `domain` 679, `important` 10,
`script` 497, `image` 395, `xmlhttprequest` 184, `subdocument` 27,
`stylesheet` 6, `document` 1, `redirect` 29, `redirect-rule` 1, `csp` 2,
`badfilter` 1, `method` 1. (These are raw-filter counts from our parser, not
the output of a converter; a filter can carry several options.)

### 2.1 Licensing

Per https://easylist.to/pages/licence.html, the EasyList repository content
is dual-licensed under **GPLv3 or later** and **CC BY-SA 3.0 or later**, with
the attribution *"The EasyList authors (https://easylist.to/)"*. Externally
hosted subscriptions referenced by the repository are not covered by that
licence.

Consequences for Altrum:

- **CC BY-SA is share-alike.** A converted rule set shipped inside Altrum's
  binary or data files is arguably an adaptation, so distributing Altrum
  with converted EasyList data could carry share-alike obligations on the
  converted data and requires clear attribution. The GPLv3 alternative has
  its own copyleft consequences. `Cargo.toml` declares `license = "MIT"` and
  the repository has **no `LICENSE` file at all yet**; the owner has not
  chosen a project licence. Choosing a licence and deciding how to carry
  third-party copyleft data into a distributed binary is an **owner
  decision**, not something to settle quietly in a feature patch.
- Attribution for converted data (and for any list bundled in Phase 5)
  must be visible to users in the settings page and in a NOTICE/CREDITS
  file, and the list version and date must be recorded. Today Altrum has no
  third-party attribution file and no list version metadata.

### 2.2 Compatibility with WebKitGTK's content blocker

WebKit's content-blocker JSON format (the only filter format WebKitGTK
exposes to apps: https://webkit.org/blog/3476/content-blockers-first-look/)
is strictly narrower than Adblock Plus syntax:

- `url-filter` is a regular expression in a restricted JS subset: `.`,
  character classes `[a-b]`, `?`, `+`, `*`, groups and `^`/`$` at the ends of
  the pattern. **No alternation `|`, no numeric quantifiers, no shorthand
  classes `\d`/`\w`, no lookaround.** A rule with those is rejected by
  WebKitGTK; a single bad pattern can make the whole rule set fail to
  compile. Altrum's own generated rules avoid backslashes and disjunctions
  for exactly this reason (unit test
  `no_generated_rule_uses_a_disjunction_or_escape`).
- Resource types are the fixed set `document`, `image`, `style-sheet`,
  `script`, `font`, `raw`, `svg-document`, `media`, `popup`;
  first-party/third-party is a separate `load-type` condition; domains go in
  `if-domain` / `unless-domain`, which are exclusive of each other.
- Actions are `block`, `block-cookies`, `css-display-none`,
  `ignore-previous-rules` and `make-https`. **There is no counterpart for**
  ABP `redirect=`/`redirect-rule=` (often used for anti-adblock and
  privacy-defence scripts), `csp=`, `removeparam=`, `replace=`, `header=`,
  `method=`, `denyallow=`, scriptlets, procedural cosmetic filters, and
  certain cosmetic exceptions. A third-party evaluator's published
  conversion counts for a similar engine (adblock-webkit-convert, WebKitGTK
  2.52.5, September 2026) were roughly 124,800 of 126,600 EasyList filters
  converted with ~1,800 skipped, and ~103,400 of ~103,500 EasyPrivacy
  filters with ~100 skipped — i.e. most network rules map mechanically, but
  the skipped ones are precisely the redirect/scriptlet/parameter-stripping
  rules that modern trackers rely on.
- Rule **order matters**: `ignore-previous-rules` only affects earlier
  rules, and exception rules must be emitted after the rules they exempt.
  EasyList's `@@` exceptions and `important` also have to be ordered
  correctly.
- WebKitGTK gives no per-page "blocked" counter to the app, so any
  integration would still have no blocked-count UI.

### 2.3 Coverage and false positives

- EasyList + EasyPrivacy together contain 115,858 network block filters
  (before deduplication) on this snapshot, against Altrum's 118 host/path
  rules. Even
  after conversion skips, coverage of real-world trackers would be a step
  change: tag managers, pixels, fingerprinting scripts, CNAME cloaks via
  `domain=` + third-party rules, and path-level rules that host lists miss.
- The cost is false positives: EasyList rules are written by a community for
  an engine with exceptions and "badfilter" lists; a newer converter or
  slightly different matching (for example treating `popup` or `document`
  differently, or ignoring exceptions due to ordering) will break sites
  (login redirects, consent walls, video players, CDN paths). The
  reproducible check is a fixture-based false-positive suite plus a
  last-known-good fallback: if a newly converted list fails validation or
  breaks fixtures, keep the previous working set.
- Legally, `badfilter` and exception rules must survive conversion or the
  converted set behaves differently from what list authors intended.

### 2.4 Overhead and updates

- Authored host rules compile to ~118 patterns and are negligible. A
  converted EasyList + EasyPrivacy set is on the order of 100,000+ rules;
  WebKitGTK compiles it into its content-filter store and matches natively in
  the network process. This was **not benchmarked in Altrum** — the engine
  cost would need measuring (rule compile time on first run, memory in the
  network process, page-load delta) before shipping.
- Lists change daily (EasyList header says "Expires: 4 days"). Bundling a
  snapshot makes updates a per-release task; a network update would be a
  new outbound connection, needs explicit user consent and a UI to control
  it, must use HTTPS with validation, must not silently fall back to stale
  or unvalidated lists, and needs a transactional "last known good" store.
  The brief for this phase deliberately excludes silent downloads, so
  nothing is fetched at runtime today.

### 2.5 Decision for this phase

**Do not bundle or convert EasyList/EasyPrivacy in Phase 4.** Reasons:

1. **Licensing needs owner approval.** The project has no licence file yet;
   shipping CC BY-SA 3.0+/GPLv3+ converted data raises attribution and
   share-alike questions only the owner can decide.
2. **No converter/validation pipeline exists.** Writing a faithful
   ABP → WebKit-JSON converter with ordering, exceptions, option mapping,
   validation (compile with WebKitGTK) and fixture regression is a project
   of its own; a half-converted list with broken exceptions would be worse
   than the honest curated set.
3. **Nothing in the brief may be half-shipped.** The current UI states
   exactly what the bundled lists are and are not.

**Phase 5 design (recommended):**

- Owner picks the licence/attribution approach; add `THIRD-PARTY-NOTICES`
  and show list name, version, date and source in Settings.
- Add a build-time converter (a small Rust or Python tool under `tools/`)
  with unit tests for rule ordering, `@@`/`important`/`badfilter`, domain
  options, resource types and the regex subset; fail the build on any rule
  WebKit rejects.
- Bundle converted snapshots with a recorded version/SHA-256; ship a
  fixture-based false-positive regression page set.
- Keep curated categories and per-site exceptions; add "EasyList-compatible
  (bundled)" as an explicit mode, still default-off or clearly labelled.
- Network updates only with explicit opt-in, HTTPS, signature/hash check,
  last-known-good rollback and an update-now / no-automatic-updates control.
- Measure compile time, memory and page-load overhead before enabling by
  default.

## 3. Related techniques — what is and is not implemented

| Technique | Status | Notes |
| --- | --- | --- |
| Blocking by host/path (curated) | Implemented | 4 categories, standard/strict/custom, 256 per-site exceptions, bundled only |
| EasyList/EasyPrivacy rules | Not bundled | See §2.5 |
| Cosmetic filtering / element hiding | Not implemented | No `css-display-none` rules; page layout is untouched |
| Scriptlets, redirect rules, `removeparam` | Not implemented | WebKit content blocker has no counterpart for most of these; tracking-parameter stripping would have to be done by Altrum rewriting URLs, which breaks signed URLs and is skipped this phase with this justification |
| Third-party cookie blocking | Implemented (`cookie_policy`) | **Default since Phase 5: `block_third_party`** (Standard, Strict); `block_all` in Maximum; `allow` remains selectable (and old config files that say `allow` keep it) |
| Intelligent Tracking Prevention (ITP) | Implemented, default on | WebKitGTK's built-in; interacts with the cookie policy |
| Global Privacy Control (GPC) | Implemented as JS signal, **default on since Phase 5** | `navigator.globalPrivacyControl` in every frame at document start; **not** an HTTP `Sec-GPC` header |
| Do Not Track (DNT) | Implemented as JS signal, default off (on in Strict and Maximum) | Independent of GPC; `navigator.doNotTrack = "1"`, `window.doNotTrack = "1"`; **not** a `DNT` HTTP header |
| HTTPS-first | Implemented, **default on since Phase 5** | Typed or omnibox-loaded `http://` addresses are tried over https first; skipped for local/private network hosts; falls back once on connection failure, never on a certificate error |
| Referrer control | Not offered | Altrum sets `referrer-policy: no-referrer` on its own `browser://` responses only; WebKitGTK exposes no global referrer setting |
| Storage isolation / partitioning | WebKitGTK default + ITP | Altrum does not add its own partitioning layer |
| Link auditing (`ping`) | **Always enabled by WebKitGTK 2.50+; no Altrum control** | The engine setting is a deprecated no-op and auditing always runs. A real click on a `<a ping>` link sent its `POST` in testing (WebKitGTK 2.54.5). Altrum removed its old toggle in Phase 5.1 and states the limit in Settings |
| DNS prefetching | **No Altrum control** | `enable-dns-prefetching` is a deprecated no-op since WebKitGTK 2.48 and its getter always reports `FALSE`; no toggle is shown and no claim is made |
| WebRTC | Enabled in Standard; off in Strict and Maximum | Can be switched off; no local-IP hiding control |

None of this makes a user anonymous or hides their IP address from sites
they visit. Altrum makes no such claim; see `docs/PRIVACY.md`.

## 4. Reproducing the list numbers

1. Download the two files from the URLs in §2 into a scratch directory and
   record `sha256sum`, the `! Version:` and `! Commit:` header lines.
2. Run a line parser that strips comments (`!`, `[Adblock…]`), classifies
   `@@` lines as network exceptions, lines containing `##`/`#@#`/`#?#` as
   cosmetic, counts `$option` tokens after the last `$`, and checks patterns
   for regex literals, `|`, shorthand classes and `*`/`^`.
3. The totals in §2 are the output for the 2026-12-25 19:15 UTC snapshot;
   they will drift as the lists change.

## 5. Sources

- EasyList repository licences: https://easylist.to/pages/licence.html
- EasyList: https://easylist.to/easylist/easylist.txt
- EasyPrivacy: https://easylist.to/easylist/easyprivacy.txt
- WebKit content blockers: https://webkit.org/blog/3476/content-blockers-first-look/
- Global Privacy Control: https://globalprivacycontrol.org/

## 6. Phase 5 — integration design (not implemented; blocked on owner decisions)

No third-party list code exists in Altrum yet. This section is the design a
future implementation must follow so that the licensing, faithfulness and
update requirements are all met before a single third-party rule ships.

### 6.1 Owner decisions required before any third-party list ships

| # | Decision | Options | Recommendation |
| --- | --- | --- | --- |
| D1 | Project licence | The repository currently has **no `LICENSE` file**; `Cargo.toml` says MIT. Choose and add the actual licence. | Settle D1 before D2. Nothing in Phase 5 adds a licence file. |
| D2 | List licence route for EasyList/EasyPrivacy data | (a) CC BY-SA 3.0 or later: attribution + share-alike on the converted data; (b) GPLv3 or later: copyleft on the combined work; (c) do not ship the lists. | Owner's call. If the project stays MIT, (a) with a separate notice and unmodified-share-alike converted data is the least invasive, but this is a legal judgement the owner must make. |
| D3 | Attribution | Text "The EasyList authors (https://easylist.to/)", list name, `! Version:` and `! Commit:`/date, source URL and SHA-256 shown in `THIRD-PARTY-NOTICES.md`, the About page and the blocking section of Settings. | Yes to all three places. |
| D4 | Shipping mode | (a) bundle a converted snapshot per release; (b) optional on-demand download with explicit consent; (c) both. | (a) for the first release, (b) only after the gates below exist. |
| D5 | Where converted data lives in version control | Commit converted JSON + manifest, or generate it at build time from sources pinned by SHA-256 in the repository. | Commit the sources' hashes and the generated manifest; either way the build must fail if a pinned source hash does not match. |
| D6 | Update authorisation | If (b): manual "update now" only; or an automatic version check that fetches nothing but a small manifest (still an outbound request); or fully automatic install. | Manual only. Automatic install is not recommended for the alpha. |
| D7 | Default state of the bundled list | Off by default as a separate "EasyList-compatible (bundled)" mode; or on, replacing or extending Standard. | Off by default for the first alpha; keep the curated Standard set as the default until false-positive fixtures have run on real sites. |
| D8 | Storage location and deletion | Compiled filter store already lives under the engine's data directory; downloaded source snapshots and last-known-good copies would live under `$XDG_DATA_HOME/altrum/filters/` (0600) and be listed in Data management. | Yes; deleting them must restore the bundled set. |
| D9 | Signing | No release signing key exists today. Update manifests and release artifacts would need a signature and a documented key rotation before any download path is trusted. | Required before (b); not needed for (a). |

Until D1–D3 are answered, nothing third-party may be shipped even as a
build-time option.

### 6.2 Converter pipeline (planned; e.g. `tools/abp2webkit`)

Inputs: the exact bytes of `easylist.txt` and `easyprivacy.txt` from the
URLs in §5, pinned in the repository by SHA-256 and identified by the
`! Version:` header. The converter is a small standalone program with unit
tests; it never runs inside the browser.

Translation coverage, based on the §2 snapshot:

| ABP construct | Count (EL / EP) | Handling |
| --- | --- | --- |
| Network block filter `\|\|host^…` | 59,566 / 56,292 | Converted: `\|\|` → `^https?://([^/]+\.)?`, `^` → `[/:?&=]`-style separator class, `*` → `.*`, anchored pattern compiled to a WebKit regex |
| Network exception `@@…` | 754 / 866 | Converted to `ignore-previous-rules` and emitted **after** every block rule it can exempt; a `$document`/`$elemhide`/`$generichide` exception is mapped to its nearest WebKit equivalent or the candidate is rejected |
| `$domain=a\|b` | 557 / 679 filters | `if-domain` (domains the rule applies to) with `*`-prefixed subdomain entries; `~domain` → `unless-domain`; WebKit forbids both on one rule, so a filter using both is split or rejected |
| `$third-party`, `$~third-party` | 2,169 / 4,327 | `load-type: ["third-party"]` / `["first-party"]` |
| `$script`, `$image`, `$stylesheet`, `$xmlhttprequest`, `$subdocument`, `$media`, `$font`, `$object`, `$ping`, `$websocket`, `$other` | see §2 | `resource-type`: `script`, `image`, `style-sheet`, `raw` (nearest match for XHR; verified against WebKit before shipping), `document` (subdocument vs top-level cannot be distinguished by WebKit), `media`, `font`, `svg-document`/`raw`, `raw`, `raw`, `raw`; `ping` has no exact match and is rejected or widened only with a fixture check |
| `$popup` | 2,767 / 0 | **Skipped** (no popup counter-action; popups are already blocked by the browser) |
| `$document` on a block rule | 566 / 1 | Converted to `document` only when the pattern is a whole-host block; otherwise skipped (would break top-level navigation) |
| `$important` | 0 / 10 | Ordering flag: emitted after ordinary block rules so the exception order stays correct; behaviour verified with fixtures |
| `$badfilter` | 0 / 1 | Removes the matching filter before emission |
| `$redirect=`, `$redirect-rule=`, `$rewrite=` | 8+1 / 29+1 | **Skipped** (no counterpart) |
| `$csp=`, `$removeparam=`, `$replace=`, `$header=`, `$method=`, `$denyallow=` | 3 / 2+ | **Skipped** (no counterpart; see §7 for `removeparam`) |
| `$generichide`, `$elemhide`, cosmetic `##`/`#@#`/`#?#` rules | 24,976 / 53 cosmetic, 167 generichide | **Skipped**: Altrum ships no element hiding or scriptlets in this alpha. Counts are recorded in the manifest so the gap is visible |
| Regex literal `/…/` | 23 / 7 | Accepted only if it already fits WebKit's regex subset, otherwise rejected |
| Alternation `\|` inside the pattern, shorthand classes `\d`/`\w`, quantifiers, lookaround | 13 / 1 | **Rejected** (WebKit's `url-filter` subset forbids them); expanding alternation into several rules is allowed only when the expansion stays exact |

Validation gates on every candidate (all must pass or the candidate is
discarded as a whole — one bad regex makes WebKitGTK reject the entire
filter):

1. Every emitted `url-filter` is checked against the same restricted grammar
   the WebKit content blocker accepts (unit tests mirror it).
2. The JSON is compiled by WebKitGTK itself (`WebKitUserContentFilterStore`
   via the bundling step) and the compile result is checked before the set
   is marked active.
3. A local fixture suite runs with the candidate active: sign-in redirect
   chain, payment-style form POST, video/audio element, consent banner,
   CDN-hosted script and image, and a page whose tracker host is blocked
   (the only case where a request must disappear). Any fixture regression
   rejects the candidate.
4. A manifest is written next to the output: source URLs, list version and
   date, source SHA-256, output SHA-256, per-option counts and skip counts.

Costs that must be measured once a converter exists (none are measured
today, so none are quoted): conversion time, output JSON size, first-compile
time in WebKitGTK for ~100,000+ rules, network-process memory delta, and
page-load delta on the fixture set. The measurement method is the same
process-isolation method used in `docs/PERFORMANCE.md`.

### 6.3 Optional update flow (only if the owner chooses D4b/D6 manual)

1. The user opens Settings → Tracking protection and presses "check for a
   list update". The confirmation states the exact URL that will be
   contacted, that it is an outbound request, and that no browsing history,
   URLs or identifiers are sent.
2. Altrum fetches the pinned list URL over HTTPS with a size cap (8 MiB per
   list), refuses redirects to other hosts, and records the response
   SHA-256 and the `! Version:` header.
3. The candidate is converted and passes the four validation gates in §6.2
   **in a staging location**; the active set is not touched while this runs.
4. On success the staged set is promoted atomically to "current" and the
   previous set is kept as "last known good". On any failure the candidate
   is deleted, the previous set stays active and the UI says which gate
   failed.
5. Settings shows active version, date, source and SHA-256, with a "roll
   back to previous" button and a "remove downloaded lists" button (D8).
6. There is no automatic installation and no background check; if the owner
   later authorises a version-only check (D6), it must be a separate,
   explicitly enabled switch with its own explanation.

No such code exists in this alpha: the settings page and this document say
that nothing is downloaded.

## 7. Tracking-parameter removal — investigation and decision

**Not implemented.** Altrum does not rewrite, strip or reorder query
parameters on any navigation. The reason is not effort: there is no safe,
general way to tell a tracking parameter from a parameter the site needs,
and a wrong guess breaks sign-in, payments and signed downloads.

Parameters that look like trackers but are routinely required:

- **Signed URLs**: AWS S3/SigV4 (`X-Amz-Signature`, `X-Amz-Credential`,
  `X-Amz-Date`, `X-Amz-Expires`), CloudFront (`Signature`,
  `Key-Pair-Id`, `Policy`), Azure Blob/SAS (`sig`, `se`, `sp`, `sv`,
  `sr`), Google Cloud Storage (`X-Goog-Signature`, `X-Goog-Credential`).
  Removing any of them turns a working download into HTTP 403.
- **Payments**: Stripe and PayPal-hosted flows carry `session_id`,
  `client_secret`, `payment_intent`, `token`, `PayerID` and similar
  values in the query string.
- **Sign-in and account flows**: OAuth/OIDC `state`, `code`, `nonce` and
  `redirect_uri`; magic-link and password-reset `token` values;
  unsubscribe and e-mail-confirmation links.
- **Applications**: single-page apps commonly mirror router state, filters,
  pagination and cache-busters (`_`, `v`) in the query string; removing
  them changes which page is shown or makes the app re-request data.
- **Share and attribution identifiers**: `si`, `pp` (YouTube share
  tokens), affiliate tags. Removing referral parameters changes the
  relationship between the user and the site and is policy, not a bug fix.

Other reasons it is out of scope for the alpha:

- WebKitGTK's content blocker has no `removeparam` action (§2.2), so
  stripping would have to happen in Altrum before the URL is loaded. That
  changes the URL the user sees, the URL recorded in history and the URL a
  site's own script reads through `location.search`.
- A conservative allow-list of click identifiers (`utm_*`, `fbclid`,
  `gclid`, `msclkid`, `mc_eid`, …) needs per-site exceptions, because
  some sites use the same names for their own routing, and the list would
  need the same licensing and update discipline as filter lists.
- Testing it honestly requires a signed-URL fixture service we do not have
  in the local test suite; without that, "does not break signed URLs" would
  be an unverified claim.

If it is implemented later, the minimum requirements are: opt-in and off by
default; applied only to top-level `http(s)` GET navigations the user
initiates, never to form submissions, redirects, iframes or subresources;
a short bundled, reviewed parameter list; an always-on exemption for hosts
declared as auth/payment/signed-URL hosts; a visible indicator when a
parameter was removed; unit tests proving signed URLs are untouched; and a
local fixture suite covering redirects and payments. Until then this stays a
documented gap.

## 8. Reproducing the Phase 5 checks

- `cargo test --locked blocking::` runs the blocking rule, preset, exception
  and rule-shape tests (the generated WebKit JSON is validated as JSON and
  for forbidden regex constructs).
- The default-off-by-nothing statement can be checked by searching the
  source for network access in `src/blocking.rs`: it has no HTTP client and
  reads only the configuration and the bundled constant lists.
- The list numbers in §2 and the option counts used in §6.2 come from the
  2026-12-25 snapshot and the small parser described in §4.