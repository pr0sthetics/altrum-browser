# Security audit

> Historical record from before the rename to **Altrum Browser**. The original
> Bowser names, paths and measurements identify the builds that were tested.

> This file holds the Phase 4 audit (§1–§7) and the Phase 5 review (§8).
> Where they differ, §8 is current: in particular the clipboard permission
> finding and the permission lifecycle were revised in Phase 5.

## Phase 4 audit

Date: 2026-12-25. Scope: the Bowser source tree at the Phase 4 working state,
on the development machine (Linux, WebKitGTK 2.54.5, GTK 3, Tao 0.38,
Wry 0.58.2, webkit2gtk 3.1.0 crate bindings). This audit was performed by
reading the code and running controlled local fixtures on a nested X
display; it is not a penetration test against real websites and makes no
claim of completeness. Findings are graded Critical / High / Medium / Low as
explained at the end.

## 1. Trust model in one paragraph

Bowser runs one privileged WebView (the *chrome*) at `browser://newtab/`
with an IPC handler and the embedded HTML/CSS/JS of the browser UI. Every
web page runs in a separate, untrusted WebView on a different WebKit
context, with no IPC handler, no access to the `browser:` scheme, default
deny for permissions and web-only navigation. All internal pages (history,
bookmarks, downloads, settings, etc.) are rendered inside the privileged
chrome from data pushed over IPC; no internal page is ever loaded as a web
page. The trust boundary is therefore: **anything a web page can do must be
treated as attacker-controlled, and its only route to the browser is through
WebKitGTK's own UI-process interfaces** (navigation, new-window requests,
permission requests, downloads, dialogs). `docs/ARCHITECTURE.md` §16 records
the Phase 4 decisions.

## 2. What was reviewed

| Area | Where | Result |
| --- | --- | --- |
| Chrome/site isolation | `src/browser/mod.rs` (`build_chrome`, `build_content`), `src/app/mod.rs` | OK — separate contexts, only chrome gets IPC + `browser:` protocol |
| Asset serving & path traversal | `src/browser/mod.rs::serve_asset`, `src/privacy/mod.rs::trusted_asset_path` | OK — fixed allow-list of three embedded files, no filesystem reads, raw-path `..`/`%`/query rejected, CSP + `nosniff` + `no-referrer` |
| IPC validation | `src/commands/mod.rs`, `src/app/events.rs` | OK — closed tagged enum, `deny_unknown_fields`, 64 KiB message cap, every field length-checked |
| Internal pages | `src/internal/`, `src/ui/assets/app.js` | OK — data-only; values inserted as text nodes, never `innerHTML`; CSP `style-src 'self'`, no inline script |
| Navigation restrictions | `src/privacy/mod.rs::is_allowed_site_url`, `navigation_allowed` | OK — http/https/about:blank (+ `about:srcdoc` subframes); `file:`, `data:`, `javascript:`, `blob:`, `ftp:`, `browser:` refused in site views |
| URL / origin validation | `src/privacy/mod.rs` | OK — strict URL parsing; session URLs strip credentials; origin comparison is on serialized origins |
| JS injection boundaries | `src/browser/controls.rs` (`FRAME_PROBE_SCRIPT`, `gpc_dnt_script`), `src/app/mod.rs` | OK — constants only, no page input concatenated; GPC/DNT script is fixed text |
| Cross-origin frames & permissions | `src/browser/controls.rs::install_permission_handler` | Hardened in Phase 4 — see §4 |
| Popups / new windows | `src/app/mod.rs` (`PopupBudget`, `POPUP_LIMIT`, `POPUP_WINDOW`) | OK — at most 3 new tabs per source tab per second; only web URLs open |
| Downloads | `src/downloads/mod.rs` (`sanitize_filename`, `unique_destination`), `src/browser/mod.rs::DownloadBridge` | OK — path separators/control chars stripped, no overwrite (`set_allow_overwrite(false)`), pre-existing files never touched, private windows keep downloads in memory only |
| Filesystem access from web content | whole tree | OK — no page-reachable file API; `open_path`/`reveal_path` are only called from user commands |
| Session restore | `src/app/mod.rs::restore_or_new`, `privacy::session_url` | OK — only http(s) with host, credentials stripped, corrupt/missing file falls back to a new tab, private windows never read or write the session |
| Private windows | `bowser --private` | OK — separate process, in-memory downloads and permission decisions, no history/bookmarks/session writes, no instance registration |
| TLS certificate handling | `src/browser/mod.rs` `connect_load_failed_with_tls_errors` | OK — returns `false` (never load anyway, no certificate bypass, no custom handler that could weaken it) |
| Permission attribution | see §4 | **Medium residual risk** — no reliable requester-origin API for sensitive kinds; conservative denial is the mitigation |
| Config / DB corruption | `src/config/mod.rs`, `src/store/` | OK — unparseable `config.toml` is left untouched and defaults used; corrupt DB is renamed `.invalid[.N]`, newer schema is never rewritten, permissions are re-validated on load |
| Resource exhaustion | permission queues, tab counts, history/bookmark sizes | Partly hardened — see §3 |

## 3. Phase 4 changes made from the audit

1. **Bounded permission state.** `PendingPermissions` (requests waiting for
   the frame probe or the user) is capped at `MAX_PENDING_REQUESTS = 16`
   per window, and the prompt queue at `MAX_PROMPTS_PER_TAB = 4` per tab.
   Requests beyond a limit are denied immediately with a notice instead of
   growing memory or the prompt list without bound.
   (`src/browser/controls.rs`, `src/app/mod.rs::on_permission_requested`,
   unit test `pending_request_and_prompt_queue_limits_are_finite_and_pure`,
   e2e fixture `/perm-spam.html`.) In practice a notification flood is
   already stopped one layer lower: **WebKitGTK coalesces concurrent
   `Notification.permission` requests from one page into a single pending
   prompt and resolves the duplicates as denied at once** — an eight-request
   fixture measured seven immediate denials and one waiting prompt, so the
   four-prompt cap could not be reached by that route in e2e and remains a
   second line of defence verified by its unit test.
2. **Permission probe deadline.** The isolated-world frame probe is now
   raced against a 2 s timer (`PROBE_TIMEOUT`). A page that blocks its main
   thread around a request can no longer leave the request (and its prompt
   slot) hanging; it is denied with "the page did not answer the safety
   check in time". A shared settled flag makes the timer and the probe
   callback mutually exclusive. (e2e fixture `/perm-busy.html`: the click
   handler asks and then blocks its main thread for 3.8 s with no timer gap;
   the request is denied at the 2 s deadline and the probe's late answer
   ~1.8 s later is ignored — confirmed in the development log.)
3. **Cross-site storage access is never granted.**
   `WebsiteDataAccessPermissionRequest` (a third-party frame asking to use
   its first-party cookies) is denied explicitly without consuming a queue
   slot, with a specific reason shown in the privacy dashboard. Earlier it
   fell through to the generic path and would have been shown as "Use a
   browser feature" once the frame probe passed, which could have granted
   cross-site cookie access on a page whose probe momentarily looked clean.
4. **Nothing already working was weakened**; no WebKitGTK setting that
   protects users was turned off.

## 4. Permission attribution — the central finding

**Question.** Before showing a permission prompt, can Bowser reliably learn
*which origin (and which frame)* asked, using WebKitGTK 2.54.5 as installed?
If yes, implement attribution; if not, keep the secure denial.

**What was checked.** The GIR/headers of the installed WebKitGTK 2.54.5 and
the `webkit2gtk` 3.1.0 crate, plus the authoritative documentation:

- `WebKitWebView::permission-request` has the signature
  `(WebKitWebView *self, WebKitPermissionRequest *request)` —
  https://www.webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.permission-request.html
  The signal handler receives only the view and the request. There is no
  frame, no origin, and no browser-context argument.
- The `WebKitPermissionRequest` interface itself has only `allow()`/`deny()`.
  Of the request classes Bowser handles, **none** of geolocation,
  notification, user-media (camera/microphone), pointer-lock, device-info
  or media-key-system exposes a security-origin getter. (The Phase 3.1 GIR
  inspection looked for a getter on each of the eight handled kinds; the
  bindings expose none.)
- Only two request classes carry an origin or domain:
  `WebKitWebsiteDataAccessPermissionRequest` (`requesting_domain`,
  `current_domain`, since 2.30 —
  https://webkitgtk.org/reference/webkitgtk/stable/class.WebsiteDataAccessPermissionRequest.html)
  and `WebKitXRPermissionRequest` (`security_origin`). `PermissionStateQuery`
  also has a security origin, but it is the async query API, not a
  synchronous source of truth for an incoming request.
- WebKit's own GTK reference browser (MiniBrowser, `BrowserTab.c`) does what
  a naive browser would do: it calls `webkit_web_view_get_uri(webView)` to
  label the dialog "Allow geolocation request?". That is the *committed
  top-level document*, not the requesting frame, so in a page with embeds
  it attributes the request to the page, not to the frame that asked.

**Conclusion.** There is no reliable requester-origin or requesting-frame
API for the sensitive permission kinds. A "fix" based on
`webkit_web_view_get_uri()` would be an unreliable heuristic that could
attribute an embedded frame's request to the top-level site and train the
user to grant permissions to the wrong origin. Bowser therefore keeps the
conservative rule from Phase 3.1 and hardens it (Phase 4):

1. A request with no web origin (about:blank, error page, opaque origin) is
   denied at once.
2. Before any prompt, an **isolated script world** (`bowser-permission-probe`)
   inspects the committed document for child browsing contexts and
   `iframe/frame/object/embed/fencedframe` elements. Page scripts cannot
   tamper with the DOM accessors the probe uses. Anything other than
   `frames=0;nodes=0` — embedded frames, unreadable layout, probe error —
   denies the request with the reason "it came from a page with embedded
   frames, so the requesting origin cannot be identified reliably".
3. The probe is asynchronous, so the origin is re-checked after it answers;
   a page that navigated in between is denied as stale.
4. The probe is bounded by a 2 s deadline (new).
5. A pending request can only be answered while it is at the front of the
   queue and its origin still matches (Phase 3.1: `front_of_queue`, origin
   re-verification at answer time).

**What this means for users.** On a page with any frame (ads, embedded
videos, captchas, payment widgets, even an invisible tracking pixel
iframe), camera, microphone, geolocation, notification and the other
sensitive permissions are denied without a prompt. Top-level pages without
any embedded element are prompted as before. The prompt only appears when
Bowser can tie the request to the top-level origin with reasonable
confidence. The permission dashboard shows the denial reason.

**Residual risk.** Medium, inherent to WebKitGTK: a top-level page that
contains a frame *only after* the probe ran but *before* the user answers
is not detected (the origin re-check catches navigation, not a newly added
same-origin iframe). The window between probe and answer is the time the
user takes to read the prompt. The request would then be attributed to the
top-level origin that was committed when it was asked — which is the origin
the user is looking at and sees in the prompt. Exploiting this requires the
user to read the prompt and click Allow; hiding the prompt is not possible
because the prompt is native chrome UI above the page. Phase 5 should
subscribe to DOM mutation/top-frame events or a WebKit fix that exposes the
requesting origin, and drop the denial-at-any-frame rule when it exists.

**Tested in Phase 4** (controlled fixtures, `tests/e2e/server.py` +
`tests/e2e/run.sh`, fresh profile per group):
- cross-origin nested frame (`/perm-cross.html` → `localhost` child →
  `127.0.0.1` grandchild): geolocation request denied without a prompt, no
  permission stored;
- a frame inserted by script right before the request (`mode=add`):
  auto-denied;
- a pre-existing frame removed right before the request (`mode=remove`):
  the request waits for a prompt, Escape denies, nothing stored;
- a page that asks and then blocks its own main thread for 3.8 s with no
  timer gap (`/perm-busy.html`): no prompt is shown, the request is denied
  at the 2 s probe deadline (the page reports the denial when it unblocks),
  nothing stored, window alive;
- eight concurrent notification requests from one click
  (`/perm-spam.html`): WebKitGTK refuses seven at once and leaves one prompt
  waiting; Escape answers it and all eight end denied, never granted,
  nothing stored;
- the page navigates itself away while its prompt is pending (`mode=nav`):
  no grant, no denial report, nothing stored, next page works;
- tab closed while its prompt is pending (`mode=close`): the view is
  destroyed and the pending request is denied, so the closing page may
  report "denied" as it goes away but never a grant; nothing stored, the
  next request in the remaining tab still prompts and answers normally;
- after all of the above a normal top-level notification request still
  prompts and is answered by Escape.

**Not tested / environment-blocked.** A real `WebsiteDataAccessPermissionRequest`
is not triggered by the loopback fixture (ITP/storage partitioning did not
raise one in this setup), so that branch is covered by code review and the
unit-level behaviour only. Cross-window revocation while a prompt is open
was exercised at the database level in Phase 3.1, not by clicking revoke in
a second window. Private-window prompt isolation was verified in Phase 3.1
by running `--private` separately; it was not repeated in the new fixtures.

## 5. Area-by-area notes

### 5.1 Chrome ↔ site isolation
- Chrome: `build_chrome` in `src/browser/mod.rs`; the only WebView created
  with `with_ipc_handler`, the `browser:` custom protocol and the embedded
  assets. It runs in its own WebKit `WebContext`.
- Sites: `build_content`; separate context, no IPC handler, no custom
  protocol. A site view cannot resolve `browser://` URLs (the scheme is
  registered only on the chrome context). `is_allowed_site_url` refuses
  `browser:` in navigation regardless.
- The chrome has no network privileges it does not need: CSP is
  `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'
  data:; font-src 'self' data:; connect-src 'self'; base-uri 'none';
  form-action 'none'`, so the UI can only load its three embedded assets.
- **Finding: none.**

### 5.2 IPC
`src/commands/mod.rs`: messages are a tagged enum (`#[serde(tag = "cmd")]`),
each variant struct uses `#[serde(deny_unknown_fields)]`, unknown commands
fail deserialization, and parsed messages larger than `MAX_IPC_BYTES`
(64 KiB) are rejected before parsing. String fields (titles, URLs, search
terms, settings values) are length-checked when converted. Responses to the
UI are built by Rust from typed structs, never string-formatted JSON.
The UI inserts every server string as a text node (`textContent`),
including titles, URLs and download names; Bowser does not render site
favicons or other page-supplied images in its chrome.
- **Finding: none.** Note: IPC is one-way from the chrome WebView; the site
  WebViews have no IPC channel at all, so a compromised page cannot send
  commands.

### 5.3 Internal pages
Internal pages (`browser://history/` etc. as typed addresses, plus the
settings page) are rendered by the chrome from a JSON snapshot. They are
never served over HTTP and never loaded into a site view. Destructive
actions go through a two-step inline confirmation and, for settings, a
validate → atomic save → apply pipeline. `clearConfirm()` and the 3.5 s
timer reset on every snapshot so a confirmation cannot be carried across
navigation.
- **Finding: none.**

### 5.4 Navigation, redirects, popups
- `navigation_allowed` allows http(s) and `about:blank` in site views plus
  `about:srcdoc` for inline frames; everything else is refused. The
  restriction applies to subframes too, because WebKitGTK's decide-policy
  signal does not distinguish main frame from subframe (documented in the
  code comment; the App-level handler additionally rejects non-web URLs on
  main-frame events).
- New-window requests: `PopupBudget` allows at most 3 per source tab per
  1 s window; only web URLs are opened; the opener is not given a handle
  to the new tab.
- **Finding: none.** Residual (Low): the popup budget limits count, not
  what the opened page may do; a user can still be sent to an unwanted
  page in a new tab, which is normal browser behaviour.

### 5.5 Downloads and filesystem
- `sanitize_filename` strips path separators, control characters, leading
  dots and reserved names; `unique_destination` never overwrites; the
  WebKit download is created with `set_allow_overwrite(false)` and a
  pre-existing file is left untouched. Destinations are chosen by the app
  (default `~/Downloads` or the configured directory), not by the page.
- Opening and revealing files only happen from a user click in the
  downloads list, never automatically after a download completes. The path
  passed to `open_path`/`reveal_path` is the one Bowser itself recorded.
- **Finding: none.**

### 5.6 Session restore and history
- The session file stores titles and URLs only for http(s) URLs with a host;
  credentials are stripped before writing (`privacy::session_url`). On
  load every URL passes `session_url` again; anything else is dropped.
- A corrupt or missing session starts a normal new tab. Private windows
  never read or write it.
- **Finding: none.**

### 5.7 Private windows
`bowser --private` is a separate process: in-memory download list, in-memory
permission decisions, no history/bookmark/session writes, no instance
registration, no housekeeping. Private windows do not share cookies with
normal windows because they run in a separate process with a private
profile directory (`storage::ensure_private_dir`).
- **Finding: none.** Limitation: this is isolation by separate process and
  data directory, not a hardened anonymity network; it offers no protection
  against network observers or fingerprinting. See `docs/PRIVACY.md`.

### 5.8 TLS
`connect_load_failed_with_tls_errors` returns `false` and the load fails;
Bowser installs no certificate handler that would accept invalid
certificates and does not expose a "continue anyway" button. Certificate
verification is entirely WebKitGTK's.
- **Finding: none.** Limitation: Bowser inherits the system trust store and
  WebKitGTK's TLS implementation; security updates arrive through the
  distribution's WebKitGTK package (see "Dependencies" below).

### 5.9 Config and database corruption
- `config.toml`: unknown or invalid values fall back to defaults with
  warnings, the file is not rewritten on load, and invalid artwork
  performance values are repaired to defaults on the next save (e2e q10).
  A config that cannot be parsed is left untouched on disk, built-in
  defaults are used and a warning is shown; the next save writes valid TOML.
- `bowser.db`: schema v2, rollback journal, `synchronous=FULL`,
  `secure_delete=ON`, 0600 permissions. A corrupt database is renamed
  `bowser.db.invalid[.N]` and a fresh one is created; a newer
  `user_version` is left untouched rather than downgraded. Permissions
  read from the database are re-validated against known kinds and origins.
- **Finding: none.**

### 5.10 Resource exhaustion
- Permission state is now bounded (see §3). Remaining limits were already
  in place: history/bookmark queries are paged; the outbound network log
  and diagnostic reports are bounded (`NETWORK_LOG_LIMIT = 200`,
  `DIAGNOSTIC_LIMIT = 50`); search suggestions are local.
- Verified limit of the flood defence: because WebKitGTK coalesces
  concurrent notification permission requests, the per-tab prompt queue cap
  (`MAX_PROMPTS_PER_TAB = 4`) was not reachable through the notification
  fixture; a page mixing kinds (notifications, geolocation, microphone)
  produced one pending request per kind in a development run, i.e. three
  prompt-capable kinds on this machine (no camera device), still below the
  cap. The cap is unit-tested and remains a bound for browsers or future
  WebKit versions that deliver more concurrent requests.
- Residual (Low): the number of open tabs is not capped (as in every
  desktop browser); each tab is a WebKitWebView and memory grows with
  tabs. The application benchmark records RSS per tab so the cost is
  known, not hidden. Tab creation is user-driven; pages cannot open tabs
  beyond the popup budget.

## 6. Things this audit did not verify

- Real-world malicious sites, tracker scripts and anti-bot behaviour.
- WebKitGTK's own sandboxing (bubblewrap/seccomp) as configured by the
  distribution; Bowser does not disable it. Whether the sandbox is active
  on a given system depends on the distribution's WebKitGTK build; it was
  not inspected at runtime on this machine.
- Browser-process memory safety beyond what Rust guarantees (unsafe blocks
  and FFI in the GTK/WebKit bindings were not audited).
- Network-level attacks (DNS, MITM with a trusted certificate, proxy
  configuration).
- Wayland, HiDPI and multi-monitor behaviour.

## 7. Severity key and current assessment

- Critical — remote code execution or privilege escalation without user
  action. **None found.**
- High — serious compromise of user data or browsing isolation with
  realistic preconditions. **None found.**
- Medium — security-relevant limitation with a realistic (if narrow)
  precondition or an incomplete defence. **One: permission attribution for
  embedded frames is unavailable in WebKitGTK; mitigated by automatic
  denial on any page with frames, an isolated-world probe, a deadline and
  origin re-checks; the residual window is between probe answer and user
  answer.**
- Low — hardening opportunities and normal browser behaviours (tab count
  unbounded, popup pages themselves, no per-site certificate exception UI
  by design, content blocking is curated lists rather than a full
  EasyList-compatible engine — see `docs/TRACKING-PROTECTION.md`).

See `docs/ALPHA-READINESS.md` for the overall alpha assessment and the
Phase 5 recommendations.
## 8. Phase 5 review — permission lifecycle, fail-closed cache, frame attribution

Date: 2026-12-25. Scope: the same tree after the Phase 5 hardening, built
with the same toolchain in the same VM. This is a self-review: code reading,
unit tests and local fixtures (the end-to-end suite and a manual driver). It
is not a third-party review.

### 8.1 Confirmed defects found and fixed

| # | Defect (before Phase 5) | Why it mattered | Fix | Severity |
| --- | --- | --- | --- | --- |
| S1 | The in-memory `permissions_cache` was loaded once at startup and trusted for the life of the window. If the database could not be read at startup (locked by another instance, I/O error), or a decision was revoked by another instance afterwards, the cache could still hold "allow" and grant a request without asking. | A grant could outlive its revocation or rest on a store the browser could not read — the opposite of failing closed. | `permissions_cache` is refreshed from the store on every request (`refresh_permissions_cache`); a read failure sets `permissions_verified = false`, no stored decision is honoured, the request is denied with a notice, and the flag/notice clears only when a later read succeeds. Unit test `permission_cache_fails_closed_when_a_refresh_fails_and_recovers_on_success`; e2e checks "p5: with the database locked a request is denied instead of using the stale cached allow", "p5: nothing was granted while the database was locked" and "p5: Escape answers the recovered prompt and that denial is reported too" (another connection holds `BEGIN EXCLUSIVE` for 7 s). | Medium (local precondition) |
| S2 | A permission request was tied only to its tab id and origin. A prompt raised by a document could be answered after that document had been replaced by a same-origin navigation or reload (or after a reload started while the prompt was open); the decision was then applied to the WebKit request, and an "always allow" wrote a lasting grant attributed to an origin whose document had never asked. | Same-origin transitions are the common case on login and SPA pages; a stale prompt could grant a permission to a new document the user was not looking at when they asked. | `DocumentEpoch` per tab, bumped when a load starts, on web-process termination and on tab close. Each request carries `PermissionTicket { id, tab_id, document, origin }`; the ticket is checked on arrival, when the frame probe returns, when the prompt is answered (same main-loop turn, before `allow()`), and on every decision. Mismatch → deny, no prompt, no stored write. Unit test `permission_tickets_are_bound_to_tab_document_and_origin`; e2e checks for in-flight same-origin navigation, immediate reload, and navigation while the prompt is visible. | Medium |
| S3 | Any WebKit permission request class Bowser did not recognise was mapped to a generic `other` kind. "Always allow" for `other` was written as a stored `(origin, other)` row, and later unknown classes asking for the same origin would match that stored allow. | A future or uncommon WebKit request type could inherit a broad permanent grant the user never understood. | `other` was removed from `PERMISSION_KINDS`; `known_permission_kind` accepts only the eight named kinds. An unknown class is denied immediately with "unsupported permission type (<class>); Bowser does not grant it" and is never stored. Unit coverage in the kind/label tests; the generic "other" label path still exists only as a display fallback. | Low–Medium |
| S4 | Clipboard requests were documented as not existing in WebKitGTK. In 2.54.5 `WebKitClipboardPermissionRequest` exists (not wrapped by the crate version in use). Left unmapped it would now have been denied as unknown — safe, but clipboard-reading pages could never work. | Correctness of the permission model and of the documentation. | `request_class_name` matches the type name and maps it to its own `clipboard` kind, which goes through the normal prompt and stored-decision path. Earlier claims ("clipboard access is not wrapped") were corrected in `docs/ARCHITECTURE.md`, `docs/LIMITATIONS.md` and `docs/PRIVACY.md`. The mapping is unit-tested; the end-to-end clipboard fixture was not driven through the UI. | Low (documentation and coverage) |
| S5 | If writing a "lasting" decision failed, the decision was logged and still applied in memory for the rest of the session (later identical requests were answered from the cache without a prompt). | A decision the user asked to last was silently session-only; a failed write could still create a de-facto temporary grant the UI had called permanent. | On a write failure the cache is not updated, the request is answered for this request only, the failure is logged, and a notice says the lasting decision could not be saved. | Low |

### 8.2 Embedded-frame attribution — verified against the WebKitGTK API

Checked against WebKitGTK 2.54.5 introspection data (`WebKit2-4.1.gir`)
and headers:

- `WebKitPermissionRequest` exposes only `allow` and `deny`. The
  `permission-request` signal carries the request object and nothing about
  the requesting frame, except for the subclasses below.
- No `frame`, `frame-created` or `main-frame` accessor exists on the
  permission request classes or on the signal.
- `WebKitGeolocationPermissionRequest`, `NotificationPermissionRequest`,
  `UserMediaPermissionRequest`, `PointerLockPermissionRequest`,
  `DeviceInfoPermissionRequest`, `MediaKeySystemPermissionRequest`,
  `ClipboardPermissionRequest` and
  `InstallMissingMediaPluginsPermissionRequest` have **no** method at all
  (or only a description); there is no requester origin, frame id or
  top-level distinction to read.
- `WebKitWebsiteDataAccessPermissionRequest` is the only exception:
  `get_requesting_domain()` and `get_current_domain()` exist. Bowser
  denies every cross-site storage-access request and names both domains in
  the notice — it never allows one.
- `WebKitXRPermissionRequest` carries a security origin, but XR is not a
  supported kind, so it is denied as unknown.
- Frame objects (`WebKitFrame`: id, main-frame flag, URI, JS contexts) are
  part of the web-process extension API and are not delivered with
  permission requests in the UI process.

**Conclusion.** A frame's permission request cannot be reliably attributed
to an origin with WebKitGTK 2.54.5. Bowser's rule is therefore conservative:
a request is attributed to the top-level page only when the committed
document contains no child browsing context and no `iframe`, `frame`,
`object`, `embed` or `fencedframe` element, as measured by a probe in an
isolated script world (`bowser-permission-probe`) that page scripts cannot
tamper with; otherwise the request is denied with "it came from a page with
embedded frames, so the requesting origin cannot be identified reliably".
If the probe itself fails, the request is denied. The probe result is
accepted only if the document epoch is unchanged and the tab's origin is
still the recorded origin.

**Residual (architectural limitation, Medium).** A page that has no frames
when probed can insert one after the probe has answered and before the user
answers the prompt. The grant is still scoped to the tab's origin and
document (a navigation or reload invalidates it), and the request was made
by the top-level document at that time; the residual is that a frame added
later in the same document shares the tab's origin for this purpose. Closing
this needs upstream support (a requester origin or frame token on
permission requests); it cannot be fixed inside Bowser without such an API.

**Cost.** Any top-level page with an embedded frame cannot prompt for
permissions in this alpha, even for itself. That is a compatibility
trade-off, not a defect being hidden: it is listed in
`docs/LIMITATIONS.md` and the release notes.

### 8.3 Regression review (area by area)

| Area | What was re-checked in Phase 5 | Result |
| --- | --- | --- |
| Privileged IPC | Command enum is still closed and validated; the new permission fields (`document`) come from the Rust side, not from page input; `PermissionDecision` still answers by id only and ids are main-loop generated | No new defect. The ticket check narrows what an id can resolve. |
| Internal URLs / `browser:` scheme | Asset allow-list, path rejection and CSP unchanged; about page shows `env!("CARGO_PKG_VERSION")` (now `0.1.0-alpha.1`), inserted as text | No change. |
| Untrusted page JS | New JS is limited to the settings page (sidebar, search, `<details>` help) rendered inside the privileged chrome from settings data; all inserts remain text nodes; no new inline style or script | Reviewed; CSP still `style-src 'self'`, no inline handlers. |
| URL validation and HTTPS-first | New `https_first_applies` only *removes* rewrites for loopback/private/local names; it never rewrites to a less safe scheme or bypasses certificate errors; unit test covers loopback, RFC 1918, link-local, CGNAT, ULA, mapped IPv4, single-label and local suffixes | No new defect. |
| Downloads and temp files | Untouched in Phase 5; extraction/run of the packaged binary created only the normal profile; no temp files left by the package test | No change. |
| Private storage | Private windows start with `(vec![], true)` — no store, cache treated as verified-empty so behaviour equals "nothing stored"; the store write path is skipped in private windows as before | Reviewed. Fail-closed logic does not turn into a denial loop in private windows because there is no store to fail. |
| Session integrity | Session handling unchanged; Phase 5 build writes the same session format | No change. |
| Resource exhaustion | `MAX_PENDING_REQUESTS` (16) and `MAX_PROMPTS_PER_TAB` (4) unchanged; denied requests are removed from pending state; the epoch map has one entry per tab and is removed on tab close; settings search is client-side over a fixed settings object | Reviewed; no unbounded new structure. |
| Permission cache refresh | One small synchronous SQLite read per request (indexed per-origin query); not reachable from pages without a permission request | Acceptable cost; measured only indirectly through the e2e timing. |

### 8.4 What the Phase 5 review did not verify

- The clipboard prompt through the real UI (`/clip.html` fixture exists,
  unit mapping is tested, UI path unexercised).
- A real concurrent second instance revoking a permission while the first
  shows a prompt (the shared 7-second `BEGIN EXCLUSIVE` lock is the e2e
  equivalent; database-level revocation while a prompt is open is covered
  by the cache refresh on the next request, not while a prompt is waiting).
- Embedded-frame behaviour on pages whose frames are created by script
  during the probe window (the static and dynamic frame fixtures report
  denial; the race window itself cannot be forced deterministically).
- A third-party security review, fuzzing of the IPC parser, and the
  Rust/GTK/WebKit FFI boundaries.

### 8.5 Phase 5 severity summary

- Critical: **none found.**
- High: **none found.**
- Medium: **one security limitation** — embedded-frame permission
  attribution is not exposed by WebKitGTK; mitigated by denial on any page
  with frames, the isolated-world probe, epoch/origin checks and the
  same-turn ticket re-check; residual window described in §8.2.
- Low: tab count unbounded; popup pages; no certificate-exception UI by
  design; curated blocking lists; GPC/DNT as page-visible signals only
  (no HTTP header); clipboard prompt path untested through the UI.

Process risks (licence, unrun hosted CI, untested install on a real
distribution) are not code defects; they are tracked in
[ALPHA-READINESS.md](ALPHA-READINESS.md) and [REPOSITORY.md](REPOSITORY.md).

## 9. Phase 5.1 addendum (final candidate, 2026-12-25)

Phase 5.1 changed four areas and re-ran the local checks on the final
binary (`0.1.0-alpha.1`, sha256 `b4f467db…`). This is a continuation of
§8, not a new independent audit.

### 9.1 Re-verification of the §8 findings

| Area from §8 | Phase 5.1 check | Result |
| --- | --- | --- |
| Stored permission decisions fail closed | Unit tests in the store module and the e2e read-failure scenarios in `tests/e2e/run.sh` | Pass on the final candidate (194 unit tests, 435 e2e checks, 0 failed) |
| Request ticket bound to tab, document epoch and origin | Unit tests plus e2e permission prompts (allow once, allow always, deny, revocation, navigation invalidation) | Pass |
| Unknown request classes denied; clipboard is its own kind | Unit tests | Pass |
| Requests from pages with embedded frames denied | Unit tests; listed as a disclosed limitation (video-call sites) | Unchanged, pass |
| Lasting decision that cannot be saved reported as one-shot | Unit tests | Pass |
| Privacy presets honest about their values | New unit and e2e cases: contradicting values become `custom`; named blocking preset wins over disagreeing flags; load never rewrites the file | Pass; behaviour changed as described in [ARCHITECTURE.md](ARCHITECTURE.md) §20.3 |

These are automated checks written by the same project. They reduce the
chance of regressions in the paths they cover; they are not a third-party
security review and do not cover UI paths, prompts or engines that the
tests do not exercise. See §6 ("Things this audit did not verify") — that
list still applies.

### 9.2 Hyperlink auditing — residual privacy finding

On the installed WebKitGTK 2.54.5 the `enable_hyperlink_auditing` setting
is deprecated and does nothing: auditing is always enabled. Testing
confirmed it — clicking a `<a ping>` link in Bowser sent `POST /ping?tag=audit`
to the ping URL while the old Bowser setting still asked for auditing to be
off. The same applies to `enable-dns-prefetching`, which is a no-op whose
getter always returns false.

What changed: the two switches and every claim attached to them were
removed from `PrivacyConfig`, the presets, the settings UI and the
documentation. Old `config.toml` keys with those names are ignored with a
warning and dropped on the next save. Settings → Privacy has a read-only
line stating the engine limit. No `<script>`-injection workaround was added
(it would interfere with page scripts and links for a minor signal).

Severity: **Low** (privacy). A site can learn that a link was clicked via
the `ping` request regardless of any Bowser setting; a tracking link can
do the same through its own redirect, and the click itself already tells
the destination. It is disclosed in [LIMITATIONS.md](LIMITATIONS.md),
[PRIVACY.md](PRIVACY.md) §7 and [TRACKING-PROTECTION.md](TRACKING-PROTECTION.md).
Not a confirmed defect after the switches were removed; no control is
claimed.

### 9.3 Clear-on-exit coordination — new code, reviewed

`storage::ExitCoordinator` introduces shared/exclusive `flock` files in
`$XDG_DATA_HOME/bowser` (`exit-lock`, `exit-close.gate`,
`exit-close.pending`), created with mode 0600. Reviewed points:

- Locks are advisory and scoped to one data directory; a process that
  cannot open or lock them refuses to close only when its own setting or a
  pending marker would require a clear, and otherwise closes normally.
- The pending marker is written **before** a window that must clear closes
  and removed only after WebKitGTK reports success; a failed clear keeps
  the window open and takes the shared lock back.
- Private windows never touch the coordinator, so private browsing cannot
  trigger or delay a clear of the normal profile.
- `clear_on_exit` still clears cookies, cache and website storage of the
  normal profile through WebKitGTK's website-data manager. Site permissions
  and other profile database rows are not part of that call; that is
  unchanged from Phase 5.
- Failure modes covered by unit tests: another window still open, mixed
  settings, stale marker left by a closed instance, missing site-data
  directory, marker write failure. Covered end to end: two real instances
  on one profile, close order, cookie surviving the first close and gone
  after the last.
- Not covered: a kill -9 between marker write and clear, two windows on
  different data directories sharing one WebKit website-data store (not a
  supported setup), NFS or other filesystems where `flock` semantics
  differ.

Severity: none found; the failure directions keep the window open rather
than reporting a clear that did not happen.

### 9.4 Open items at the end of Phase 5.1

| Item | Status |
| --- | --- |
| Confirmed Critical or High code defects open | None known. The four Phase 5.1 blockers (Debian version ordering, no-op privacy switches, preset inconsistency, clear-on-exit across instances) are fixed and covered by tests |
| Dependency advisory check | Only the manual RustSec lookup recorded in [DEPENDENCIES.md](DEPENDENCIES.md) §3; `Cargo.lock` has not changed since that lookup, so its result still covers the final tree. `cargo-audit` / `cargo-deny` are not available in this environment and no new live lookup was made in Phase 5.1 |
| Hosted CI | Workflow updated; **not run** (no authorised remote) |
| Release signing | Not configured; process documented in [REPOSITORY.md](REPOSITORY.md); no keys generated |
| Independent security review | Not performed |
| Licence | Unresolved owner decision ([LICENSING.md](LICENSING.md)) |
| Ubuntu 24.04 installed-package run | Blocked by the test container (see [INSTALL.md](INSTALL.md#install-results-phase-51)) |


