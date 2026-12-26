# Compatibility and reliability — Phases 4 and 5

> Historical record from before the rename to **Altrum Browser**. The original
> Bowser names, paths and measurements identify the builds that were tested.

Date: 2026-12-25. Environment: development VM (Debian testing/unstable
userland, 4 CPU cores, no GPU acceleration, nested Xephyr `:98` at
1400×1000 with no window manager, Bowser window 1280×820), release binary
`target/release/bowser` (sha256 `71ab9ae3…`), WebKitGTK 2.54.5, GTK 3.24.49.
The VM has working outbound internet access; page loads therefore depend on
the VM's network path as well as on Bowser.

**Sections 1–4 are the Phase 4 record** and describe the Phase 4 binary
(`71ab9ae3…`, 362 local checks). **Section 5 is the Phase 5 record**: the
final `0.1.0-alpha.1` binary (sha256 `2b2597d2…`), 393 local checks and a
fresh run of the same ten public sites.

This file records two different kinds of evidence:

1. **The automated local suite** (`tests/e2e/run.sh`, 362 checks, local
   fixture server only) — the reliability regression net.
2. **A small manual public-site smoke check** (`tests/compat/smoke.sh`, ten
   sites plus one unresolvable host) — evidence that real pages render, not a
   compatibility guarantee.

## 1. Automated reliability evidence (local fixtures)

`tests/e2e/run.sh` on the release binary: **362 passed, 0 failed**
(16:53:18–17:02:05; details in
[ARCHITECTURE.md](ARCHITECTURE.md#172-end-to-end-suite-testse2erunsh-local-fixtures-release-binary)).
Without re-listing every check from the README, the areas it drives on the
real binary and real WebKitGTK are:

- navigation: omnibox input (URLs, search, `javascript:` and other refused
  schemes, credentials stripped from history), redirects, HTTPS-first
  fallback, back/forward/reload/stop, error pages for refused or unresolvable
  hosts, download responses;
- tabs: create/close/reopen/switch/reorder limits, popup budget, per-tab
  process crash and recovery (title and URL kept), private windows;
- find in page (match counts, wrap, restart, pending resets), zoom
  (per-site, persistence, reset);
- history and bookmarks (visit merging, search, delete, clear, retention,
  Netscape HTML import/export round-trip), downloads (naming collisions,
  partial-file cleanup, ownership across instances, interrupted rows);
- session save/restore, corrupt and newer-version session files, the
  single-writer lock, clean close;
- internal pages' store-backed rendering and the settings save/repair path;
- permissions (prompts, stored decisions, cross-instance revocation,
  withdrawn prompts, embedded frames, stalled page, flood, navigation and
  tab close while pending), cookies and site-data clearing, content blocking
  lists and exceptions;
- artwork controls, parameter validation and the Phase 4 performance preset
  round-trip.

Not covered by the suite: anything on the public internet, logins, payments,
DRM, media playback, printing, the native file dialogs' interaction with a
real desktop, Wayland/HiDPI, or a screen reader. See
[LIMITATIONS.md](LIMITATIONS.md).

## 2. Public-site smoke check

`tests/compat/smoke.sh` (in the repository; manual, not in CI) was run once
on a fresh profile: one tab, each URL typed into the omnibox with
`xdotool type` and opened with Enter, `WAIT=12` seconds after the first title
change before the screenshot and final title were taken, one site after
another in the order below.

**What the millisecond column is:** the time from Enter until the window
title first changed. That is the moment the tab left the new-tab page; it is
**not** the time until the page finished rendering (no full-load timing was
recorded). The right-hand column is the window title 12 s or more later,
after the document had reported its own title.

| Site | URL | Enter → first title change | Window title at capture | Rendered? | Screenshot |
|---|---|---|---|---|---|
| example | https://example.com/ | 281 ms | Example Domain — bowser | yes | `artifacts/phase4-compat-example.png` |
| wikipedia | https://en.wikipedia.org/wiki/WebKit | 279 ms | WebKit - Wikipedia — bowser | yes | `artifacts/phase4-compat-wikipedia.png` |
| mdn | https://developer.mozilla.org/en-US/ | 286 ms | MDN Web Docs — bowser | yes | `artifacts/phase4-compat-mdn.png` |
| github | https://github.com/ | 288 ms | GitHub · Change is constant. GitHub keeps you ahead. · GitHub · GitHub — bowser | yes (hero, header and cookie banner visible) | `artifacts/phase4-compat-github.png` |
| hackernews | https://news.ycombinator.com/ | 300 ms | Hacker News — bowser | yes | `artifacts/phase4-compat-hackernews.png` |
| debian | https://www.debian.org/ | 295 ms | Debian -- The Universal Operating System — bowser | yes | `artifacts/phase4-compat-debian.png` |
| gnu | https://www.gnu.org/ | 301 ms | The GNU Operating System and the Free Software Movement — bowser | yes | `artifacts/phase4-compat-gnu.png` |
| duckduckgo | https://html.duckduckgo.com/html/?q=webkitgtk | 809 ms | webkitgtk at DuckDuckGo — bowser | yes (results list) | `artifacts/phase4-compat-duckduckgo.png` |
| w3c | https://www.w3.org/ | 312 ms | W3C — bowser | yes | `artifacts/phase4-compat-w3c.png` |
| lwn | https://lwn.net/ | 309 ms | Welcome to LWN.net [LWN.net] — bowser | yes | `artifacts/phase4-compat-lwn.png` |
| (error) | https://nonexistent.invalid/ | — | nonexistent.invalid — bowser | Bowser error page: `Error resolving "nonexistent.invalid". Name or service not known.` | `artifacts/phase4-compat-error-invalid.png` |

How "rendered" was decided: by looking at each screenshot (saved in
`artifacts/`, unedited frames of the 1400×1000 display) for the site's own
layout and content. The script cannot make that judgement and does not try
to; if a site had shown an error page or the previous site's content, the
title and screenshot would show it. Text, images, CSS layout, web fonts and
scripts all ran (for example GitHub's sign-in header and cookie notice,
Wikipedia's menus, DuckDuckGo's server-rendered results).

### gnu.org failed once on the first attempt — recorded, then explained

The first execution of the same sequence (17:13–17:15) ended with
`www.gnu.org — bowser` and a Bowser error page reading "Operation was
cancelled" in the `gnu` slot, while the other nine sites rendered. A
follow-up attempt with a 50 s wait failed the same way. On the host at the
same time `curl https://www.gnu.org/` took 21.3 s to complete the TLS
handshake and return 200, a `HEAD` attempt was reset by the peer, and a
later `curl` attempt got no handshake at all within 24 s — the network path
to that host was stalling. Two retries in Bowser after that loaded the site
normally (title changed after ~1 s over https and ~3 s over http), and the
final run in the table loaded it on the first try with the full document
title. So this was a flaky host path, not a reproducible rendering failure,
but the "Operation was cancelled" error page is what Bowser shows when the
network process reports a cancelled load; it is reported here rather than
hidden. Whether the same stall on another network produces a clearer
message is untested.

## 3. Compatibility failures and limits (honest list)

- **No failures in the final run.** Ten of ten public sites rendered and the
  unresolvable host produced the expected error page.
- **One transient failure**, gnu.org as described above: one cancelled load
  during a host-side TLS stall, then normal loads.
- **Sample size and context.** Ten sites, one session, one network path, one
  browser build, 12 s of settle time per page. Sites requiring a login, DRM,
  WebCodecs, heavy WebGL, video conferencing, or anti-bot challenges were not
  visited. Long-lived single-page apps, scrolling, forms, file uploads and
  downloads on public sites were not exercised; their Bowser-side machinery
  is covered by local fixtures instead.
- **No page-load timing claim.** The recorded milliseconds measure only when
  the tab left the new-tab page. DuckDuckGo's 809 ms (search query) is the
  outlier; nothing here says how long any page took to become fully
  interactive.
- **Content blocking.** The `standard` preset was active. No visited page
  visibly broke; GitHub and DuckDuckGo rendered with their own cookie
  banner / results. This is not evidence that blocking never causes false
  positives — see [TRACKING-PROTECTION.md](TRACKING-PROTECTION.md).
- **Not verified:** the rest of the README's
  [not-verified list](LIMITATIONS.md) (Wayland, HiDPI, audio/video, printing,
  screen readers, native dialogs on a real desktop, etc.).

## 4. Reproducing

```
# automated suite (local fixtures; needs Xvfb or Xephyr, xdotool, xclip, openssl)
BOWSER_BIN=$PWD/target/release/bowser bash tests/e2e/run.sh

# public-site smoke check (manual; needs internet, xdotool, ffmpeg)
DISPLAY=:98 XDOTOOL=/path/to/xdotool tests/compat/smoke.sh /tmp/bowser-compat
cat /tmp/bowser-compat/results.tsv     # then look at the PNGs in that folder
```

`tests/compat/smoke.sh` expects no other Bowser window on the display and
writes the screenshots and `results.tsv` into the directory given as its
argument. The run recorded above took about 2 min 40 s (12 s settle time per
site).
## 5. Phase 5 record (0.1.0-alpha.1)

Date: 2026-12-25. Final release binary `target/release/bowser`, version
`0.1.0-alpha.1`, 4,995,816 bytes, sha256
`2b2597d236b9fbfeebe93ad9175b3e4e126a9804dc6ed6d556cae4cf89101eec`. Same
VM, toolchain and WebKitGTK/GTK versions as §1 (Xephyr `:97` for this run,
no window manager, no GPU, no audio device).

### 5.1 Local reliability suite

`tests/e2e/run.sh` on the final binary: **393 passed, 0 failed** (the Phase 4
count was 362; 32 checks are new and one was replaced — 27 `p5:` permission
lifecycle checks and 5 new-profile privacy defaults / presets checks). Run
on nested Xephyr `:98`; log ends
`passed: 393  failed: 0`, `E2E-EXIT=0`. Details and the list of new checks
are in [VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md).

### 5.2 Public-site smoke check

The same `tests/compat/smoke.sh` sequence as §2 (one fresh profile, one tab,
URL typed into the omnibox, `WAIT=12`, 1400×1000 frame captured after the
wait) was run once on the final binary. It completed without a retry or
failure in about 2 min 20 s: all ten sites left the new-tab page and the
unresolvable host showed the error state.

| Site | Enter → first title change | Window title after the wait | What the screenshot shows | Classification |
|---|---:|---|---|---|
| example | 287 ms | Example Domain — bowser | Example's current multilingual "documentation examples" page, styled | rendered |
| wikipedia | 316 ms | WebKit - Wikipedia — bowser | Article text, infobox with the WebKit logo, sidebars, appearance panel, images | rendered |
| mdn | 282 ms | MDN Web Docs — bowser | Hero, navigation, search, promo images and ad slots | rendered |
| github | 288 ms | GitHub · Change is constant. … · GitHub — bowser | Header, hero, e-mail and sign-up controls, cookie banner with Accept / Reject / Manage cookies | rendered (no control pressed) |
| hackernews | 318 ms | Hacker News — bowser | Ranked story list, login link, colours and fonts | rendered |
| debian | 335 ms | Debian -- The Universal Operating System — bowser | Blue banner, DebConf photo, spiral artwork, Download button | rendered |
| gnu | 332 ms | The GNU Operating System and the Free Software Movement — bowser | Top banner, GNU header and navigation, video poster with play button, sidebar | rendered; at capture the tab still read "The GNU Opera…" and the status bar `LOADING` — subresources were still arriving; the full title was reported by the end of the wait. No stall this time (contrast §2) |
| duckduckgo | 1662 ms | webkitgt at DuckDuckGo — bowser | Server-rendered results list at `html.duckduckgo.com` | rendered |
| w3c | 274 ms | W3C — bowser | Hero text, nav, illustration, language links | rendered |
| lwn | 296 ms | Welcome to LWN.net [LWN.net] — bowser | Two-column front page, login form, logo, section bars | rendered |
| (error) | — | nonexistent.invalid — bowser | White page with `Error resolving “nonexistent.invalid”: Name or service not known`; the status bar shows `! could not load 'nonexistent.invalid': Error resolving "nonexistent.invalid": N…` | error state as expected. The body text is WebKit's plain error page, not a styled Bowser page; the Bowser notice is in the status bar |

Four representative frames are kept in the repository:
`artifacts/phase5-compat-wikipedia.png`, `phase5-compat-github.png`,
`phase5-compat-duckduckgo.png`, `phase5-compat-mdn.png`. The other seven
frames and `results.tsv` from this run are in the scratch directory
`/tmp/opencode/compat_p5/` (not committed).

**How "rendered" was decided:** by looking at each screenshot for the site's
own layout, text, images and styling — not by the title change (which only
means the tab left the new-tab page) and not by the script. The timings
above are Enter → first title change, not load time.

**What this check does not show.** No public-site interaction was
exercised: no link, button, form field, cookie-banner choice, sign-in,
redirect chain or upload. Video/DRM playback (for example YouTube),
JavaScript-heavy applications (for example Reddit), HTML5 audio output,
Canvas/WebGL-heavy pages and long-running single-page apps were **not
tested on public sites** in this phase; the VM has no audio device and no
GPU, so playback and GPU rendering could not be verified here. Those items
remain unverified in [LIMITATIONS.md](LIMITATIONS.md); the "rendered"
column must not be read as a compatibility guarantee.

### 5.3 Failures and limits in this phase's run

- No site failed and no retry was needed in the Phase 5 run; gnu.org, which
  had stalled twice in the Phase 4 run (§2), loaded on the first attempt.
- The GNU capture was taken while subresources were still loading; the page
  content was already visible and the title completed afterwards. Whether a
  slower network would leave the tab in `LOADING` longer was not measured.
- Example.com now serves a different page than in Phase 4; that is a site
  change, not a Bowser change.
- Everything else listed in §3 ("Compatibility failures and limits") still
  applies.

## 6. Phase 5.1 record (final candidate)

Date: 2026-12-25. Final release binary `target/release/bowser`, version
`0.1.0-alpha.1`, 5,009,896 bytes, sha256
`b4f467db424f8a709d501eacff7170f13c1bc96cfb43df4f0c74d485898ed5de`. Same
host and engine as §1 (WebKitGTK 2.54.5, GTK 3.24.49, Xephyr displays, no
window manager, no GPU, no audio device), except where an installed
distribution package was used (job 3 below).

### 6.1 Automated suite on the final candidate

`tests/e2e/run.sh`: **435 passed, 0 failed** (Phase 5 had 393). The 42 new
checks cover the Phase 5.1 changes: named presets reverting to `custom`,
blocking-preset flag reconciliation, partial and invalid preset configs,
no rewrite of the config file on load, the removed engine no-op switches,
clear-on-exit across independent instances on one profile (including the
pending marker and mixed-config case), and the re-run permission lifecycle.
A full list with pass/fail/blocked status is in
[VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md).

Local fixtures (job 8 of that record) are the only place where forms,
uploads, downloads, dialogs, clipboard on a fixture page, permission prompts,
tabs, back/forward, session restore and content blocking were exercised
end to end.

### 6.2 Public sites on the final candidate

`tests/compat/smoke.sh` was run once on the final binary with a fresh
profile (1400×1000 frame, `WAIT=10`): all ten sites left the new-tab page
and the unresolvable host showed the error page. Enter → first title change
(not load time): example 280 ms, wikipedia 287, mdn 288, github 286,
hackernews 287, debian 295, gnu 301, duckduckgo 336, w3c 293, lwn 301.
Screenshots and `results.tsv`: `/tmp/opencode/compat51/smoke/` (scratch,
not committed).

A separate **interactive** session followed, on a second fresh profile with
the same binary, typing into pages and using the mouse (window 1400×1000;
screenshots in `/tmp/opencode/compat51/`):

| Site / target | What was exercised | Observed | Classification |
| --- | --- | --- | --- |
| en.wikipedia.org/wiki/WebKit | load; click the search field; type `ASCII art`; Enter; select all + copy; Alt+Left; Alt+Right | Article with images, infobox and sidebars rendered. Search submitted and the tab became `ASCII art - Wikipedia`. Ctrl+A then Ctrl+C put 41,863 bytes of page text on the X clipboard. Alt+Left returned to `WebKit - Wikipedia`, Alt+Right went forward again. | **Fully exercised and working** |
| github.com | load; click **Reject** in the cookie banner; mouse-wheel scroll | Header, navigation, sign-up controls and the cookie banner rendered. Reject dismissed the banner; the below-fold sections (developer ticker, 225M+ counter) rendered after scrolling. In the first capture, and after scrolling, the homepage hero area showed GitHub's animated grid background but not the headline `Software still starts with you` that the Phase 5 capture showed. Sign-in was not attempted. | **Partially working** (hero headline not seen; consent interaction and scrolling work) |
| html.duckduckgo.com/html/ | load; click the query field; type `webkitgtk 2.54 release notes`; Enter | Query submitted; server-rendered results list with titles, URLs and snippets rendered. The omnibox kept showing the form's action URL (`/html/`), which is the URL the no-JavaScript form posts to, so that is correct rather than stale. | **Fully exercised and working** |
| developer.mozilla.org/en-US/ | load; mouse-wheel scroll | Dark-themed front page with navigation, cards and sticky header rendered; scrolled to the news and contributions sections. No link was opened. | **Fully exercised and working** (rendering and scrolling only) |
| www.youtube.com | load; wait 10 s | Signed-out shell rendered: header, search field, sidebar (Home, Shorts, Subscriptions) and the "Try searching to get started" panel that YouTube shows to fresh signed-out profiles. No video was opened and no audio device exists on the test host. | **Partially working** (shell renders; playback and audio not tested) |
| www.reddit.com | load; wait 10 s | Feed rendered with subreddit sidebar, post text, voting controls and a sign-in modal ("Continue with Google"). An inline promoted video showed `This video cannot be played.` Login was not attempted. | **Partially working** (feed renders; the embedded ad video did not play) |
| 127.0.0.1:8098 (local paste fixture) | new tab; click an input; Ctrl+V of known clipboard text; close tab | The input received `clip-check-51` (the page mirrored it into the title as `val:clip-check-51`); Ctrl+W returned to the previous tab. | **Fully exercised and working** |
| nonexistent.invalid | load | WebKit error page and Bowser's status-bar notice as in §5.2. | Error state as expected |

Not tested interactively on public sites: signing in, posting, uploading,
paying, downloads from public sites, media playback with sound, fullscreen
video, DRM, screen sharing, WebGL-heavy games, or long-lived single-page
apps. Reddit's and YouTube's shells loading does not mean every script on
them works. The VM has no audio device and no GPU, so audio output and
hardware-accelerated rendering could not be assessed; those remain NOT
TESTED.

### 6.3 Installed-package browsing (Linux Mint 22.3 and Debian 13)

The package-installed `/usr/bin/bowser` in each isolated root filesystem
was launched against a local HTTP fixture page: on both Mint 22.3
(WebKitGTK 2.50.3) and Debian 13 (WebKitGTK 2.54.5) the window opened,
created an owner-only profile and rendered the fixture page (see
[INSTALL.md](INSTALL.md#install-results-phase-51)). On Mint, after the
remove → reinstall → upgrade-to-`0.1.0~alpha.2` sequence, the relaunched
installed browser restored the previous session tab and the modified
artwork setting. No public site was loaded from inside either root
filesystem, and Ubuntu 24.04 could not be taken through installation in
the unprivileged test container, so its runtime behaviour is NOT TESTED.

