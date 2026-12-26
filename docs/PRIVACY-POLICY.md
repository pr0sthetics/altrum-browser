# Altrum privacy policy (alpha)

Applies to Altrum 0.1.0-alpha.1. Altrum is a free, local desktop browser for
Linux built on GTK 3 and WebKitGTK. This page is written for people who use
Altrum; the longer technical notes are in [PRIVACY.md](PRIVACY.md).

## The short version

- Altrum has **no account system, no telemetry endpoint, no analytics and no
  ads**. There is no Altrum server to send anything to.
- The **optional data-sharing switches** in Settings all start off, and
  turning one on stores a preference only: this alpha has no code that
  transmits anything for them.
- Your **history, bookmarks, settings, permissions, session and downloaded
  files** are stored on your own computer.
- Like every web browser, Altrum **does send data to the sites you visit
  and to your DNS resolver** — that is what browsing is. Altrum does not
  hide your IP address and is not an anonymity tool (it is not Tor, and it
  has no proxy or VPN).
- Diagnostics are **created only when you ask for them**, and stay on your
  computer.

## 1. What Altrum itself collects

Nothing. Altrum has no server, no analytics SDK, no crash-reporting service
and no update check. Its dependency list contains no HTTP client library;
the only network connections that come from Altrum are the page loads,
address-bar navigations and searches you ask for.

Settings → Privacy contains six optional data-sharing categories (usage
statistics, performance diagnostics, crash reports, error reports, feature
usage, remote search suggestions). Every category is off by default and can
be changed on its own. In this alpha, enabling a category only saves your
preference; no transmission exists for any of them. The settings page says
"stored locally: yes · transmission unavailable: no endpoint exists" on
every enabled row.

## 2. Data that leaves your computer when you browse

These are ordinary web requests. They come from the page you opened and the
web engine, not from Altrum's own reporting.

| Destination | What is sent | When |
| --- | --- | --- |
| Websites you visit | The request itself: IP address, TLS handshake, URL, headers a browser normally sends, and the cookies your settings allow | Every page and every resource on it (scripts, images, fonts, frames, media, WebSocket, fetch) |
| Your DNS resolver | Host names you look up | Every new host, through the system resolver or WebKitGTK |
| Your search engine | The search terms you submit | When you search from the address bar or a search form (the default engine is DuckDuckGo; you can choose another in Settings, each with its own policy) |
| Sites you download from | The usual download request and cookie | When you start a download |

Things worth knowing about those requests:

- **Cookies.** New profiles block third-party cookies by default and turn on
  WebKitGTK's Intelligent Tracking Prevention. First-party cookies are still
  accepted unless you choose "block all". Websites can still recognise you
  by IP address, browser fingerprint or first-party sessions.
- **GPC and DNT.** The Standard preset turns on Global Privacy Control and
  leaves Do Not Track off; Strict and Maximum turn both on. They are
  JavaScript-level signals (`navigator.globalPrivacyControl`,
  `navigator.doNotTrack`) that a site may honor or ignore. WebKitGTK does
  not let Altrum add `Sec-GPC` or `DNT` HTTP headers, so servers that only
  read headers will not see them.
- **HTTPS-first.** An `http://` address you open is tried over HTTPS first.
  If the HTTPS connection fails, Altrum tries the original `http://` address
  once; a certificate error is never bypassed. Local and private network
  addresses are not upgraded.
- **WebRTC.** On by default because video calls need it. It can be turned
  off, at the cost of video-call sites not working.
- **Hyperlink auditing ("ping") and DNS prefetching cannot be switched
  off by Altrum.** WebKitGTK 2.50 and newer always enables link auditing
  (clicking a link with a `ping` attribute sends its report), and its
  DNS-prefetch setting is a deprecated no-op. Settings → Privacy states
  these engine limits instead of showing switches that do nothing.
- **Content blocking** uses a small rule list built into Altrum. No filter
  list is downloaded, no request is checked against a remote reputation
  service, and Altrum does not report blocked requests to anyone. New
  profiles use the Standard set (trackers, ads, telemetry); Strict adds
  social widgets. It is not a comprehensive tracker blocker and does not
  hide page elements.
- **Engine background traffic.** WebKitGTK may contact the network on its
  own for things like certificate validity (OCSP/CRL) checks, and the
  distribution's build may enable other engine features with their own
  network behavior. Altrum cannot see or log those requests.

## 3. Data stored on your computer

The table uses new installation defaults. If you have only a Bowser profile,
Altrum uses the existing `bowser` directories and `bowser.db` in place.
If both profiles exist, Altrum uses its own. Open `browser://about` to
check your paths before deleting any files.

| What | Where (default) | How it is protected |
| --- | --- | --- |
| Settings | `~/.config/altrum/config.toml` | Owner-only file permissions; written atomically; editing it never rewrites it on load |
| History, bookmarks, download history, site permissions | `~/.local/share/altrum/altrum.db` | SQLite database with owner-only permissions, full-sync commits and secure delete |
| Open tabs and last closed tab | `~/.local/share/altrum/session.json` | Only http(s) addresses, credentials stripped |
| Diagnostics you create | `~/.local/share/altrum/diagnostics/` | Scrubbed of addresses, queries, titles, paths and page content; never sent |
| Cookies, caches, local storage, IndexedDB, service workers | `~/.local/share/altrum/webkit/` and `~/.cache/altrum/` | Managed by WebKitGTK |
| Downloaded files | `~/Downloads` or a directory you choose | Never overwritten without asking in the save dialog; the page cannot pick the path |
| Exports and reports you request | Folders shown in Settings → Advanced | Only when you press the button |

Windows opened with "new private window" run as a separate browser process
with temporary website storage: they keep no history, bookmarks, session or
cookies after they close, and their permission answers apply only to that
window. Private windows hide activity from the person using the same
computer afterwards. They do not hide it from websites, your network
operator or your DNS resolver, and they are not anonymity.

## 4. Searches

Suggestions in the address bar are generated locally from your history,
bookmarks and open tabs; no text is sent while you type. When you submit a
search, the query goes to the search engine shown in settings. Altrum
records the visit in local history unless history is turned off or the
window is private.

## 5. Diagnostics and exports

Performance snapshots, crash-reason summaries and other diagnostic reports
are built only when you press the button that creates them. They are
scrubbed before writing and stay in your local data folder until you delete
them. Data exports (bookmarks, history, permissions, downloads, settings)
are written to the folder named in Settings → Advanced, again only on
request. Nothing is uploaded automatically, and Altrum has no upload
feature.

## 6. What this policy does not promise

Altrum does not claim that "nothing ever leaves your device": browsing
cannot work without talking to websites and resolvers. Altrum does not
stop a website from collecting what you type into its forms, what you click
or what your browser reveals about itself, and it does not make you
anonymous. Features that are incomplete are described as incomplete in
[PRIVACY.md](PRIVACY.md) and [LIMITATIONS.md](LIMITATIONS.md).

## 7. Your choices

- Change privacy presets and every individual switch in Settings → Privacy.
- Review and revoke site permissions in Settings → Website permissions.
- Clear browsing data in Settings → Data management, or turn on "clear on
  exit" (on in the Strict and Maximum presets). It clears only when the last
  normal window using the profile closes; if clearing fails, that window
  stays open and tells you.
- Turn history recording off or limit its retention.
- Delete this policy's local data by removing the files above, or by using
  the in-app controls; uninstalling Altrum does not delete them for you.

## 8. Changes and contact

When a later version changes what leaves your computer, this page will say
so and the release notes will point to the change. Existing privacy
preferences in your `config.toml` are kept across upgrades; an upgrade
never tightens a setting you chose on purpose.

This alpha has no published privacy contact address yet. Until the project
owner publishes one, report problems through the same channel that provided
your build. See [SECURITY.md](../SECURITY.md) for the security-reporting
status.
