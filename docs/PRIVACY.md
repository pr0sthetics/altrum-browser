# Privacy

This document describes what Altrum stores, where it goes, what the
optional data-sharing controls really do today, and what Altrum cannot see.
It reflects the Phase 5.1 code on 2026-12-25. Where a feature is only partial
or depends on WebKitGTK, it says so. A shorter, non-technical version for
users is [PRIVACY-POLICY.md](PRIVACY-POLICY.md).

### Privacy presets and defaults (Phase 5)

New profiles start from the **Standard** preset. Presets are named starting
points for the privacy switches only — they never change tracking
protection or website permissions, and every switch can be overridden on
its own (which labels the configuration `custom`).

| Switch | Standard (default) | Strict | Maximum |
| --- | --- | --- | --- |
| `cookie_policy` | `block_third_party` | `block_third_party` | `block_all` |
| `itp` | on | on | on |
| `clear_on_exit` | off | on | on |
| `gpc` | on | on | on |
| `dnt` | off | on | on |
| `webrtc` | on | off | off |
| `https_first` | on | on | on |

The table lists every switch a preset covers. There are no switches for DNS
prefetching or hyperlink auditing: WebKitGTK 2.48+ deprecates
`enable-dns-prefetching` (the getter always reports `FALSE`) and WebKitGTK
2.50+ deprecates `enable-hyperlink-auditing` and ignores it because auditing
is always enabled. Altrum therefore does not offer controls the engine would
ignore (see §7); old config files that still contain `dns_prefetch` or
`hyperlink_auditing` load normally, the keys are ignored and dropped on the
next save.

- **Existing profiles are not rewritten.** A `config.toml` written by an
  older Altrum spells out its own values (`cookie_policy = "allow"`,
  `gpc = false`, `https_first = false`, …); those values are read exactly
  as written. Loading a config never saves it and never changes a value.
- **A preset name is kept only while every effective value matches it.**
  After loading, a named preset that contradicts one of the values above is
  labelled `custom` (with a launch warning naming the preset); the values
  stay as written and the file is left untouched. Choosing a preset in
  Settings or the palette writes all of its values; changing any single
  individual switch afterwards makes the config `custom`. An explicit
  `preset = "custom"` stays `custom` even when its values happen to equal a
  named preset. A config that names only a preset gets the defaults for the
  missing keys: `preset = "standard"` alone stays Standard, while
  `preset = "strict"` alone does not match the defaults and becomes
  `custom`.
- **Keys missing from an old file** take the new secure defaults; a file
  with no `[privacy]` section at all becomes Standard. `dns_prefetch` and
  `hyperlink_auditing` are accepted, ignored with a warning and never
  written back.
- The preset can be changed in Settings → Privacy or from the command
  palette ("Privacy: standard preset", "… strict preset", "… maximum
  preset"). The change is validated, saved atomically and only then
  applied, like every other settings patch.
- `maximum` rejects all website cookies (`block_all`); sites that need a
  cookie to sign in will not work until the cookie policy or the preset is
  changed. Nothing here is an anonymity claim.

## 1. Principles

1. **Your data stays on your machine.** History, bookmarks, downloads,
   session, settings, permissions and cookies are files under your home
   directory; nothing is uploaded.
2. **Nothing optional is on until you turn it on.** Every optional
   data-sharing category defaults to off and is independent of the others.
3. **Declining costs you nothing.** Turning every optional category off, or
   leaving them off, does not remove or degrade any browser feature.
4. **Altrum has no server.** The dependency list (`Cargo.toml`) contains no
   HTTP client library; Altrum itself opens no analytics, telemetry, crash
   or update connection. The only network traffic that originates from
   Altrum is what you ask for: page loads, address-bar navigations and
   searches you submit (sent to the search engine you selected).
5. **No dark patterns.** Optional categories are plain checkboxes with a
   description of what, why, where, whether it is implemented, whether it is
   on, and how to withdraw. There is no "recommended" default, no nag, no
   countdown, no pre-ticked box.

## 2. What is stored locally

Locations follow the XDG base-directory variables (`XDG_CONFIG_HOME`,
`XDG_DATA_HOME`, `XDG_CACHE_HOME`) with the usual `~/.config`,
`~/.local/share` and `~/.cache` fallbacks, under a `altrum/` directory.

| Data | Location | Notes |
| --- | --- | --- |
| Settings | `config/altrum/config.toml` | Created atomically on first launch with owner-only permissions; never rewritten on load |
| History, bookmarks, download history, site permissions | `data/altrum/altrum.db` | SQLite, schema v2, `DELETE` journal, `synchronous=FULL`, `secure_delete=ON`, file mode 0600; `history.enabled` can stop history recording |
| Session (open tabs, last closed tab) | `data/altrum/session.json` | http(s) URLs only, credentials stripped; never read or written by private windows; `behavior.restore_session` can switch it off |
| Local diagnostic reports | `data/altrum/diagnostics/diagnostic-*.json` | Generated only when you ask; scrubbed; never transmitted; capped in number and size |
| Cookies, caches, local storage, IndexedDB, service workers | `data/altrum/webkit/…` | Managed by WebKitGTK; the cookies and site-data controls and "clear on exit" apply to these |
| Downloaded files | `~/Downloads` or `downloads.directory` | Never overwritten; destination is chosen by Altrum, not by the page |
| Bookmarks export | `data/altrum/bookmarks.html` | Only when you export |
| WebKit network cache | `cache/altrum/…` | Ordinary HTTP cache |
| Sign-in / certificate database | Wherever WebKitGTK puts it for the profile | Not managed by Altrum |

Private windows (`altrum --private`) are a separate process with
in-memory downloads and permission decisions, no history, bookmark, session
or instance writes. Each site view runs in WebKit's ephemeral (incognito)
context: no cookies, cache, storage or permission grants outlive the view,
and nothing is shared with normal windows or with other private tabs. They
are an isolation feature, not an anonymity feature (see §7).

## 3. Deleting your data

The settings page and command palette expose the controls below. Each acts
immediately on the listed data and is described here in the same terms the
UI uses, so you know what is and is not removed.

| Control | Removes | Leaves |
| --- | --- | --- |
| Clear history (all / range) | `history` rows in `altrum.db` (and the matching visits) | Bookmarks, downloads, settings, cookies |
| Clear downloads (finished) | Finished download records in the history list and `altrum.db` | The downloaded files on disk — delete those yourself |
| Clear cookies and site data (all, or per site) | WebKit cookies, local storage, IndexedDB, caches, service workers for that scope | History, bookmarks, settings, permissions |
| Revoke / clear permissions (all, per site, per kind) | Rows in the `permissions` table and the in-memory cache | Cookies and site data |
| Clear session | `session.json` (next launch opens one new tab) | Everything else |
| Delete diagnostic reports | `data/altrum/diagnostics/diagnostic-*.json` | Everything else |
| Reset settings | Replaces `config.toml` with the annotated defaults | History, bookmarks, cookies, permissions |
| Clear on exit (optional) | Cookies, cache and website storage when the **last normal window** using the profile closes (other normal windows closing first never clear data still in use) | History, bookmarks, settings |

Limits you should know about:

- **Deleted is deleted from Altrum's records, not necessarily from the
  disk.** `secure_delete=ON` overwrites deleted SQLite content in the
  database file, and cleared cookie/store files are removed, but copy-on-write
  filesystems, SSD wear-levelling, snapshots, backups and files you saved
  elsewhere are outside Altrum's control. Altrum makes no forensic-erasure
  claim.
- Removing rows does not shrink the database file on disk; the space is
  reused for new records.
- Private views keep cookies, cache and storage in memory only. Files you
  download in a private window are still written to disk where you save
  them; the download list is in memory and disappears with the window.
- Downloaded files are yours to delete; "clear downloads" only forgets the
  list entries, and the UI says so.

## 4. Optional data sharing (consent centre)

Settings → Privacy → *optional data sharing* lists six independent
categories, all stored as `false` in `[consent]` of `config.toml` by default:

| Category | What it describes |
| --- | --- |
| Anonymous usage statistics | Aggregate feature counts, no history/URLs/searches/content |
| Performance diagnostics | Timing and resource figures, no page content |
| Crash reports | Scrubbed report when a web process ends unexpectedly |
| Error reports | Technical error details for browser faults |
| Feature usage statistics | Which features are switched on, not what you do |
| Remote search suggestions | The address-bar text you type, sent to a suggestion service (the only category that would include a query) |

**What enabling a category does today.** It records your preference. Nothing
is transmitted, because Altrum ships no collection endpoint and names no
third party for any category. The UI says this on every row:

- off: `stored locally: no · nothing is collected or transmitted`
- on: `stored locally: yes (you enabled it) · transmission unavailable: no
  endpoint exists`

In code, `consent::authorize()` returns `TransmissionUnavailable` for every
category in all builds, and the only place a network send could be
authorised (`Authorization::Allowed`) is never produced. The privacy
dashboard's "outbound activity" log records a line with outcome
`unavailable` if anything tries. An enabled preference is never described
as transmission.

**Each row states** what would be involved, who would receive it ("No
recipient: Altrum ships no collection service and names no third party for
this category"), how long it would be kept ("Nothing is transmitted or
retained remotely. Reports you generate stay in your local data folder
until you delete them"), and its current state. The section header explains
that categories are off until switched on and that turning one off stops
any transmission for it immediately.

**Withdrawal.** Uncheck the category, or press *disable all optional data
sharing* (disabled when nothing is on). The change is saved like any other
setting and is immediate. Nothing needs to be "processed" because nothing
was sent.

**Upgrade behaviour.** Consent lives in `[consent]` in `config.toml`;
categories added in a future version default to `false` when the key is
absent, so an upgrade never switches a new category on, and user choices
already stored are preserved. Unknown or invalid values fall back to off
with a warning.

## 5. Diagnostics you generate yourself

The diagnostics section can build a local report (performance snapshot,
crash-reason summary where the engine provided one, configuration summary).
Reports are scrubbed of URLs, queries, titles, file paths and page content
before being written, are stored under `data/altrum/diagnostics/`, and are
never sent anywhere. You can view the list, inspect a file's size and time,
and delete reports individually or all at once. No diagnostic file is
created automatically in normal operation. Every text field is clamped and
control characters are stripped before writing; the list shows at most the
50 newest reports.

## 6. Outbound network log

Settings → Privacy → *outbound activity* shows the last 200 entries of
requests **Altrum itself** initiates: top-level navigations you trigger,
search queries you submit, and diagnostic actions. Each entry records the
initiator (Altrum, a website, WebKitGTK, an external service, or a
diagnostic), destination origin, purpose, a description of the data, and
the outcome. The log is kept in memory only and cleared on exit.

The log cannot see everything, and the UI says so in a fixed list:

- WebKitGTK fetches every subresource a website requests (scripts, images,
  frames, fonts, XHR/fetch, WebSocket, media). Altrum has no hook that lists
  those requests, so they are not in the log. That is the website's traffic,
  not Altrum's.
- WebKitGTK's own background traffic (safe-browsing checks if the
  distribution enables them, OCSP/CRL certificate checks, media and
  GStreamer plugins) is not visible to Altrum.
- Website-generated requests can be limited with content blocking and
  cookie settings, not enumerated here.

So: the log is a transparency record of Altrum's own actions, not a packet
capture. For a complete view of your traffic use a network tool or proxy
outside Altrum.

## 7. Privacy features and their honest status

| Feature | Default | What it really does |
| --- | --- | --- |
| Tracking protection (content blocking) | on, *standard* | Local WebKitGTK content-blocker rules from lists bundled with Altrum (trackers, ads, telemetry, social; standard/strict/custom, per-site exceptions). Curated lists, not EasyList-compatible — see `docs/TRACKING-PROTECTION.md` |
| Intelligent Tracking Prevention (ITP) | on | WebKitGTK's built-in cross-site tracking prevention; works with the cookie policy |
| Cookie policy | **`block_third_party`** (Standard, Strict); `block_all` in Maximum | `allow` / `block_third_party` / `block_all` applied to the site context's cookie manager; affects cookies, not every kind of storage |
| Clear on exit | off in Standard; **on in Strict and Maximum** | Clears cookies, cache and website storage when the last normal window using the profile closes. An earlier normal window closing does not clear (it leaves a pending request for the last one); if WebKitGTK reports a failed or incomplete clear the window stays open with a notice instead of exiting as though the data were gone. Private windows never count and always discard their own profile |
| Global Privacy Control (GPC) | **on** (all presets) | Sets `navigator.globalPrivacyControl = true` in every frame at document start. A **signal** a site may honour; not an HTTP header, and it cannot force a site to stop collecting |
| Do Not Track (DNT) | off in Standard; **on in Strict and Maximum**; independent of GPC | Sets `navigator.doNotTrack = "1"` and `window.doNotTrack = "1"`. Also a JS-level signal only; not an HTTP header |
| Link auditing (`ping`) | **no control; engine always enables it** | WebKitGTK 2.50+ deprecates `enable-hyperlink-auditing`: the setter does nothing and auditing is always enabled. A real click on a `<a ping>` link sent its `POST` to the ping URL in testing on WebKitGTK 2.54.5 even when an older Altrum config asked for auditing to be off. Altrum removed the switch and says so in Settings → Privacy → engine limits |
| DNS prefetching | **no control** | WebKitGTK 2.48+ deprecates `enable-dns-prefetching`; it does nothing and the getter always reports `FALSE`. Altrum offers no switch and makes no claim either way about prefetching |

| WebRTC | on in Standard; **off in Strict and Maximum** | WebKit WebRTC enabled as WebKitGTK ships it; turning it off removes WebRTC's non-proxied paths but breaks video-call sites. It does not expose a "hide local IP" control |
| HTTPS-first | **on** (all presets) | Rewrites typed or omnibox-opened `http://` addresses to `https://` first; if the HTTPS connection fails the original `http://` address is tried once. Certificate errors are never bypassed or downgraded. Loopback, private, link-local, CGNAT and single-label local hosts are not upgraded |
| Referrer | WebKitGTK default for web pages | Altrum sets `referrer-policy: no-referrer` on its own `browser://` responses only and offers no global referrer control, because WebKitGTK has no setting for it |
| Search suggestions | off (consent category) | Local; no remote suggestion endpoint exists |
| Private window | — | Separate process, ephemeral WebKit context per view, in-memory downloads; no history/session writes; not anonymity |

No combination of these makes you anonymous, unlinkable or "untraceable".
They reduce what is stored locally and what sites receive through the
mechanisms WebKitGTK exposes. Anyone claiming otherwise would be wrong.

## 8. Verified and not verified

Verified in the development environment on 2026-12-25:

- `Cargo.toml` / `Cargo.lock` contain no HTTP client or analytics crate;
  no hard-coded telemetry, analytics or update host exists in the source
  (searching the tree for request code finds only local loopback fixtures
  and test servers).
- Consent categories all default to off; enabling any category yields
  `TransmissionUnavailable`, not `Allowed` (unit tests in `src/consent.rs`).
- The consent centre wording and the "disable all" action are rendered from
  that state (UI review and screenshots under `artifacts/phase4-*.png`).
- Private windows and clear-on-exit behaviour were exercised by the e2e
  suite. Phase 5.1 added a two-instance profile test: closing the first
  normal window left the shared cookie in place for the second, and only
  the last normal window's close removed it (see `docs/VERIFICATION-HISTORY.md`).
- On WebKitGTK 2.54.5 a real click on a `<a ping>` link sent a `POST` to the
  ping URL even with the old `hyperlink_auditing = false` setting; that is
  why the switch was removed. A forced engine clear failure is covered by
  the coordinator unit tests and the close-path code, not by an e2e test
  (the local engine did not fail on demand).

Not verified / known gaps:

- Real GPC/DNT **HTTP headers** are not sent (WebKitGTK cannot add them as
  headers from Altrum's integration); only the JS signals are set.
- GPC/DNT set via injected script can be observed by the page and is not
  available to a document whose Content Security Policy blocks the script
  world WebKitGTK uses for user scripts — in practice WebKitGTK's
  `UserScript` path is privileged and not blocked by page CSP, but this was
  not tested against a CSP-heavy site.
- Third-party cookie behaviour under ITP varies by WebKit version and was
  not exhaustively tested against real sites.
- Real disk-full, filesystem snapshot and forensic behaviour were not
  tested.
- The outbound log covers Altrum-initiated actions only, as described in
  §6.

## 9. Phase 5.1 verification note (final candidate)

Date: 2026-12-25. Version `0.1.0-alpha.1`. These checks ran on the final
candidate binary (sha256 `b4f467db…`); details and counts are in
[VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md).

**Preset names now describe the effective values.** Standard, Strict and
Maximum come from one table (`PrivacyPresetValues`) that both applying a
preset and loading `config.toml` use. A named preset in a config file is
kept only when every effective privacy value matches that preset; if any
value contradicts it, the loaded preset becomes `custom`, a warning is
shown, the values themselves are left as written, and the file is not
rewritten. An explicit `custom` stays `custom`, any individual change
through the UI or a patch makes the preset `custom`, a partial config with
only a preset name fills the other fields with defaults before that check,
and an invalid preset name falls back to `custom` with a warning. Content
blocking follows the same rule for its `standard` / `strict` presets: the
preset name is authoritative and disagreeing category flags written beside
it are ignored with a warning and normalised in memory. Screenshots:
`artifacts/phase5.1-settings-privacy-1024.png`,
`artifacts/phase5.1-settings-tracking.png`.

**Two controls that did nothing are gone.** On WebKitGTK 2.54.5 the
hyperlink-auditing and DNS-prefetching engine settings are deprecated
no-ops; auditing is always on. Altrum no longer shows switches for them,
and Settings → Privacy → engine limits says so in one read-only line. Old
`privacy.hyperlink_auditing` / `privacy.dns_prefetch` keys load without
error, produce a warning and are dropped the next time the file is saved.
A real `<a ping>` click on WebKitGTK 2.54.5 still sent `POST /ping?tag=audit`
to the ping URL, so Altrum makes no claim of blocking it; no script-level
workaround was added. DNS prefetching is neither claimed nor controlled.

**Clear on exit is decided by the last normal window.** With two normal
instances on one profile, the first window to close does not clear (it
leaves a pending marker when its own setting asks for clearing); the last
normal window to close clears once, if its setting or a pending marker asks
for it. If WebKitGTK reports a failed or incomplete clear the window stays
open with a notice and the marker remains. Private windows never take part.
The two-instance e2e test passed on the final candidate.

**Re-checked, not re-certified.** On the final candidate: 194 unit tests
and 435 local end-to-end checks passed, including the privacy-preset,
config-load, removed-switch and two-instance clear-on-exit cases; the
outbound network log, consent-off behaviour and private-window checks from
Phase 5 still pass in the same suite. This is evidence from the local test
environment, not an independent security certification. Still not verified
here: clear-on-exit against real disk-full and crash conditions, GPC/DNT
observed by real third-party sites, WebRTC behaviour on a machine with
network interfaces other than the test host's, and any engine behaviour on
a WebKitGTK version other than 2.50.3 (Mint, installed-package launch only)
and 2.54.5 (all browsing tests).
