# Limitations

This is the full list of known limitations and what each one means in
practice. It was kept in the README through Phase 3.1 and moved here in
Phase 4 so the README stays readable; the bullets below are updated to
describe the tree at the end of Phase 5 (items that changed in Phase 4 are
marked **(Phase 4)**, items added or changed in Phase 5 are marked
**(Phase 5)**).

- **Linux (GTK 3 + WebKitGTK 4.1) only.** Other platforms fail to compile with
  an explicit message; Windows/macOS backends are a later milestone.
- **Not Blink.** A few sites sniff for Chrome or need Chromium-only APIs, and
  DRM/Widevine content will not play. Media codec support depends on the
  distro's GStreamer plugins.
- **Phase 4 scope.** Phases 3 and 3.1 added the consent centre, local
  diagnostic reports, the outbound-request log, private windows, per-site
  permission prompts, cookie and site-data controls, local content blocking,
  the extra privacy signals, the artwork picker (26 modes) and tighter
  permissions; Phase 4 hardens permissions further (caps, a probe deadline,
  explicit storage-access denial), rebuilds the artwork paint path with
  performance presets, and writes up the security, privacy, tracking,
  dependency and performance records. Not in any phase so far (and not faked):
  Vim mode, link hints, reader mode, tab groups, extensions, sync, accounts,
  a VPN/Tor mode, password management, fingerprint randomisation or a full
  EasyList/EasyPrivacy filter engine.
- **(Phase 5) What Phase 5 added and what it did not.** Phase 5 binds every
  permission request to a tab, document and origin, makes stored decisions
  fail closed when the database cannot be read, denies unknown request types
  and requests from pages with embedded frames, adds privacy presets (Standard
  / Strict / Maximum / Custom), rebuilds the settings page (sidebar, search,
  expandable explanations), optimises the Torus and Aurora artwork renderers,
  adds packaging and this documentation set. It did **not** add: a downloaded
  filter list, page-element hiding, HTTP-level GPC/DNT headers, per-site
  process isolation, a sandbox around the UI process, a password manager,
  sync, extensions, a proxy/VPN, signed packages, a code-signing key, or any
  telemetry. The store's `scope` column still only
  ever holds `normal`: private windows are separate processes that never
  write history or download rows.
- **History and bookmark search** is SQLite `LIKE` with `%term%` over the
  title and URL (and for bookmarks folder and tags) after Unicode lowercasing
  through the `altrum_fold` SQL function (see [History recording](ARCHITECTURE.md#1011-history-recording)). Because
  the pattern starts with `%`, a query with *no* matches scans the whole table
  and folds every row: **≈42 ms** measured for 50,000 history rows (p95 49 ms;
  the same scan was ≈23 ms before the Unicode fold was added), growing
  linearly with the table; queries that match rows stop early in
  `last_visit` order. Bookmark no-match scans over 2,000 rows take ≈1.7 ms.
  There is no accent folding, stemming, token index or ranking in the omnibox
  beyond the fixed source order (direct, search, tabs, bookmarks, history).
- **Internal page lists are capped at 300 rows**, newest first; the search box
  still searches the whole table. The download history keeps 500 rows. There
  is no paging, infinite scroll or "show all" control.
- **Bookmarks** are a flat list with a `/`-separated folder string on each
  bookmark: there is no folder tree, no rename/delete-folder operation (edit
  the bookmarks' folder field instead) and no drag-and-drop organising.
  Titles, folders and tags are edited as text. The URL of an existing
  bookmark cannot be changed in the editor (the editor edits the bookmark for
  that URL); delete and re-add to change it. Import keeps folder paths and
  tags but skips URLs that already exist, without updating their titles.
- **Config file regeneration.** Saving from the settings page or a palette
  theme/command rewrites `config.toml` in a canonical commented form:
  comments and formatting you added by hand are lost, and the `[keybindings]`
  table is written only when at least one override differs from the default.
  Hand edits to the file are only read at launch (restart). The settings page
  does not edit the search-engine list, custom theme colours or arbitrary
  `[keybindings]` JSON — those are TOML-first (the keybinding rows are the
  exception: they are editable on the page).
- **Palette confirmations.** The four destructive palette entries — "Clear
  all history…", "Clear finished downloads", "Restore default settings" and
  "Reset keyboard shortcuts" — need a second `Enter` on the armed entry
  (typing in the filter or moving the selection disarms it); the history and
  settings pages keep their own in-place two-step buttons. Other entries,
  including "Privacy: disable all optional data sharing" (which only switches
  consent categories off), run on the first `Enter`. "Restore default
  settings" keeps keybindings and never removes bookmarks, downloads, exported
  files or diagnostic reports; no palette entry deletes a file from disk.
- **Consent has nothing to send to.** No collection service stands behind any
  category. Enabling a category records your choice in `config.toml` and the
  dashboard says "transmission unavailable": `consent::authorize` never
  returns `Allowed` in this codebase and no request is ever made. That is
  deliberate — no endpoint is invented — but it means the switches express a
  preference and a refusal, not a working upload, and the honouring path is
  untested against a real service. A missing or unreadable `[consent]` table
  loads as all-off.
- **Outbound log blind spots.** The log is in memory only (newest 200 entries,
  cleared on exit or with its clear button) and records only what Altrum
  itself initiates and sees: top-level navigations, searches you submit, and
  diagnostic attempts (recorded as "transmission unavailable"). An entry holds
  the destination origin, never the full URL or the query. Requests made by
  page content (images, scripts, XHR, fonts) and WebKitGTK's own internal
  network activity are not visible to Altrum and are not listed; the dashboard
  says so under what the log cannot see. It is a transparency aid, not a
  packet capture.
- **Private windows are not anonymity.** A private window is a separate Altrum
  process with its own ephemeral WebKit session: no history rows, no session
  restore, no omnibox history suggestions, no stored permission decisions and
  no persistent download rows, and its web processes exit with the window.
  But the traffic is ordinary WebKitGTK traffic from your IP address, with no
  proxy, VPN or Tor; cookies last until the window closes; files you download
  and bookmarks you save stay on disk; the sites you visit and your network
  still see the requests; and the kernel may page process memory to swap or
  include it in a crash dump. Private and normal windows never share cookies
  or logins.
- **Signals and controls that are not offered.** GPC and DNT reach pages only
  through a fixed script injected at document start
  (`navigator.globalPrivacyControl`, `navigator.doNotTrack`,
  `window.doNotTrack`); WebKitGTK has no API to add an HTTP `Sec-GPC` or
  `DNT` header, so none is sent, and a site may ignore the signal. Two
  switches that used to exist were removed in Phase 5.1 because WebKitGTK
  ignores them: **hyperlink auditing** is always enabled since WebKitGTK
  2.50 (a real click on a `<a ping>` link sent its `POST` on 2.54.5 even
  with the old switch off), and `enable-dns-prefetching` is a deprecated
  no-op since 2.48 whose getter always reports `FALSE`. Altrum shows a
  read-only engine-limits note instead of controls that do nothing, and old
  config keys are ignored with a warning. WebKitGTK exposes no
  referrer-policy, DNS-over-HTTPS/secure-DNS or automatic
  website-connection setting, so no such toggle is shown. WebRTC maps to a
  real setting. HTTPS-first rewrites a typed `http://`
  address to `https://` and falls back to the original once on a
  non-certificate load failure; certificate errors are never bypassed.
  **(Phase 5)** HTTPS-first is on by default and is skipped for loopback,
  private, link-local, CGNAT, multicast and local-name addresses
  (`localhost`, `.local`, `.lan`, `.internal`, `.home.arpa`, single-label
  hostnames, …) so routers and local development servers are not upgraded.
  HTTPS-first is not HSTS and gives no protection against a first request
  that is downgraded before Altrum sees the URL.
- **Permissions limits (updated Phase 5).** The prompt covers the eight
  request kinds Altrum names (camera, microphone, geolocation, notifications,
  pointer lock, device information, DRM/media keys and clipboard) for the exact
  origin `scheme://host:port`; subdomains are not grouped and
  `http://host:port` and `https://host:port` are different origins. There is
  no generic `other` grant: a WebKit request class Altrum does not name is
  denied without a prompt and never stored. A request is bound to the tab,
  document generation and origin that asked: a reload, navigation,
  same-origin navigation, tab close or web-process termination makes it
  stale and it is denied. If the profile database cannot be read, stored
  decisions are not honoured (requests are denied with a notice) until it is
  readable again. A lasting decision that cannot be saved is reported as
  applying to that request only.
- **(Phase 5) Embedded frames are denied.** If the page that asks contains
  any `iframe`, `frame`, `object`, `embed` or `fencedframe` element or
  script-created child frame, permission requests from it are denied with an
  explanation, because WebKitGTK does not tell Altrum which frame made the
  request for most request types. This is deliberate: a frame's request is
  never attributed to the top-level origin. The cost is that a top-level
  page with any embedded frame cannot obtain geolocation, notifications,
  camera, microphone or other permissions in this alpha, even when the
  top-level site itself is asking. "Allow
  once" is not remembered; "Always allow/deny for this origin" is stored in
  the database and listed on the settings page; a global category block
  overrides stored allows without asking. Revoking a stored decision stops
  future requests from being granted without a prompt but cannot take back
  access a page already holds (for example an open capture stream or
  notifications already shown). **(Phase 5)** Clipboard requests
  (`WebKitClipboardPermissionRequest` in WebKitGTK 2.54.5) are mapped to
  their own `clipboard` kind and go through the same prompt and stored
  decisions as the other kinds; earlier phases wrongly recorded that WebKitGTK
  had no clipboard request. The mapping is unit-tested, but the end-to-end
  clipboard fixture has not been driven through the UI, so the prompt path
  for clipboard is verified only at the class-mapping level. There is no
  indicator of a permission still in use after the prompt closes.
- **Cookies and site data.** Cookie policy is one global choice (allow, block
  third-party, block all) plus WebKit's ITP toggle; there are no per-site
  cookie rules, no separate policies beyond those three modes, and no
  per-category clearing for one site: `[delete site data]` removes all WebKit
  data stored for that host. The settings page lists hosts WebKitGTK reports,
  can clear cookies through WebKit's cookie manager, or clear all website data
  (cookies, cache, local/session storage, IndexedDB, service workers, HSTS).
  "Clear on exit" runs only on a normal window's clean close path (window
  button, window-manager close, palette close); a crash, `SIGKILL` or a
  `SIGTERM` exit is not guaranteed to run it (a crash before the clear can
  leave the `clear-on-exit.pending` marker for the next last-window close).
  Since Phase 5.1 it clears only when the **last normal window** using the
  profile closes: earlier normal windows closing leave a pending request and
  do not clear data a live window is using. If WebKitGTK reports a failed
  clear, or the coordination files under `data/altrum/` cannot be written or
  checked, the window stays open with a notice and the data may still be
  present. Coordination uses advisory `flock` on a local profile directory;
  it assumes cooperating Altrum instances and a filesystem where `flock`
  works. Forcing a real WebKitGTK clear failure was not possible in the test
  environment, so that branch is covered by unit tests and code inspection,
  not by an end-to-end test. Site-data clearing never touches history,
  bookmarks, downloads, permission decisions or files on disk — those have
  their own controls.
- **Content blocking limits.** Rules are a small curated set bundled with
  Altrum — 118 rules in four categories (38 tracker, 41 advertising, 21
  telemetry and 18 social: 13 hosts and 5 path rules); `standard` enables
  100, `strict` enables all 118 and `custom` enables the categories you
  tick. Nothing is downloaded or
  updated, and the dashboard shows how many local rules are actually
  compiled. There is no per-site switch beyond the exception list (a host and
  its subdomains, at most 256 entries), no element picker or rule editor, no
  path-level or first-party rules, and no count of blocked requests — the
  dashboard says plainly that a blocked count is not available. Rules are
  applied per site WebView by WebKit's content blocker; compilation can fail
  (for example if the filter store cannot be written), in which case the
  previous rules stay active and the note says so. Blocking is a privacy
  improvement, not a guarantee: first-party analytics, fingerprinting and
  server-side tracking remain.
- **Ephemeral downloads.** When the database is unavailable or incompatible,
  or in a private window, downloads are tracked in memory only with negative
  ids: progress, cancel, completion/failure and `[open]`/`[folder]` work,
  the rows are marked "not saved to history", and they disappear when the
  window closes. The files themselves stay in the download folder.
- **Instance registry and abrupt exits.** A normal window writes a row to the
  `instances` table at startup, refreshes its heartbeat every 30 s and removes
  the row on a clean exit. `SIGTERM`, `SIGKILL`, a crash or a kill while
  blocked in a dialog leaves the row for the next launch to sweep. On Linux
  death is detected from the pid plus the `/proc/<pid>/stat` start token;
  where `/proc` is unavailable the judgment is heartbeat age alone (120 s),
  so a hung-but-alive instance there could be taken for dead and its active
  download marked `interrupted`.
- **Downloads** rely on WebKitGTK 2.54.5's download API: there is **no pause
  or resume** (the API has no such operation) and no automatic retry, so a
  failed or cancelled transfer must be started again from the page. A row
  left `downloading` by a Altrum that was killed or crashed is marked
  `interrupted` at the next launch **only when its owning instance is no
  longer alive** (the pid is gone, the process start token changed, or its
  30-second heartbeat is older than 120 s) — a second instance starting while
  the owner is still downloading leaves the active row alone. The reason is
  "browser closed before the download finished"; any partial file the dead
  transfer had created is left on disk for you to inspect or delete (it is
  not removed automatically). Rows owned by a live instance are never removed
  by the 500-row prune.
  When `ask = false` a destination that cannot be written (permissions, full
  disk, missing parent that cannot be created) is recorded as `failed` with
  the error; a disk that fills up mid-transfer shows up as a truncated
  transfer (failed, partial file removed). Real disk-full at the filesystem
  level was not exercised here. `[open]` and `[folder]` delegate to the
  system's default handler / `xdg-open`, so what happens depends on your
  desktop; Altrum never executes a downloaded file itself. With `ask = true`
  the GTK save dialog does its own overwrite confirmation; the path it returns
  is used as chosen.
- **Native dialogs.** Bookmark import and `ask = true` downloads use GTK's
  native file chooser, which is modal and not themeable by Altrum; the import
  dialog starts in the data directory.
- **Corrupt or newer database.** A corrupt database is moved aside and
  replaced with an empty one; its rows are not recovered. A database from a
  newer Altrum disables persistence for the session (nothing is recorded,
  nothing is overwritten) until a newer Altrum or a backup handles it. A
  database the store cannot interpret is never "repaired" automatically.
- **Pop-ups lose their opener** (see above), and a page opening tabs in a burst
  is limited to 3 per second.
- **One navigation policy for every frame.** Blocking non-web schemes in
  subframes also blocks `data:` iframes; `about:srcdoc` stays allowed.
  `file:` and `javascript:` URLs are refused/executed by WebKitGTK itself
  without a Altrum notice.
- **Session limits.** Saves are debounced (~2 s) and on clean exit, so a crash
  can lose the last moment of tab changes; scroll position, forms and
  navigation history are not restored. A session from a newer Altrum is left
  untouched and this version runs read-only, so it will not save until the
  file is removed or replaced. Only one instance per profile writes the
  session; other instances on the same profile run read-only with a notice.
  The lock is advisory and depends on `flock` working on the data directory's
  filesystem.
- **Memory and crash recovery.** Every loaded site tab keeps its own web
  process for as long as the tab is open; background tabs are not suspended or
  auto-unloaded. A crashed page stays on its error/blank view until you press
  `Ctrl+R`; there is no automatic reload. A WebKitNetworkProcess crash is not
  recovered beyond the affected loads failing.
- **Find** is case-insensitive with wrap-around, searches only the active page,
  and caps at 10,000 matches. Counting runs on the page's main thread in
  WebKit; on very large pages it can take a second or more (`searching…`).
  Answers are correlated by issue order (FIFO), which assumes WebKitGTK emits
  exactly one terminal signal per search/step/clear call, as measured on
  2.54.5; an unsolicited or duplicated engine signal could be attributed to
  the next pending call. At most 1024 find requests may await answers per
  WebView; beyond that new requests are dropped.
- **Printing** opens the native GTK print dialog; it was not exercised in the
  development environment.
- **Undecorated window.** Moving and resizing rely on the window manager
  supporting the standard X11 move/resize requests. If your desktop does not,
  start with `ALTRUM_NATIVE_DECORATIONS=1`. After maximize/unmaximize the
  restored size is chosen by the window manager.
- **New-tab animation cost** on software-rendered systems: **(Phase 4)** it
  stops when the new-tab page is not visible, an overlay is open or the window
  is unmapped (24.6 % → 0.12 % CPU on the test VM), but on the new tab it is
  still substantial: at the default `balanced` preset and 12 fps the 25
  animated modes measured **18.0–34.6 % of one core** (median 22.95 %) with
  the new renderer against 23.8–39.6 % (median 32.88 %) with the old one,
  while artwork off or `static` cost **2.4–2.8 %** — all figures and
  conditions in [docs/PERFORMANCE.md](PERFORMANCE.md). The default preset is
  about 29–30 % cheaper than before (bottom of the 30–50 % goal); `torus` is
  the worst mode in balanced mode (−2.9 %) because its cost is the
  ray-marched maths, not painting; the `low_power` preset saves 42–69 % at
  half resolution (pixelated) and at most 6 fps. Choose `low_power`, freeze
  with `artwork.speed = 0.0`, switch it off with `artwork.enabled = false`,
  pick `static`, or lower `fps` / `density` if you hear the fan.
- **Memory** is dominated by WebKitGTK: each loaded site WebView has its own
  web process, and two WebKit network processes exist (one per data context).
  See "Memory, processes and crashes".
- **Platform coverage of the checks.** All automated and live checks ran on
  X11 (Cinnamon/Muffin or nested Xephyr/Xvfb). Wayland, HiDPI scaling beyond
  the artwork canvas backing store, multi-monitor placement, audio/video
  playback, native printing and screen-reader accessibility were not exercised
  here; see [docs/VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md) and
  [docs/PERFORMANCE.md](PERFORMANCE.md). The GitHub Actions `e2e` job was
  written but not run on a hosted runner.
