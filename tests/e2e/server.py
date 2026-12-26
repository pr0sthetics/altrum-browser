#!/usr/bin/env python3
"""Local HTTP/HTTPS fixture server for Bowser's end-to-end checks.

Standard library only. Serves small, self-contained pages on 127.0.0.1 only;
never contacts an external site. Once both listeners are bound the chosen
ports are written to the --ready file as `http=<port>` / `https=<port>`.

Endpoints (both listeners):
  /redirect        302 -> /target.html
  /target.html     page titled "Bowser Redirect Target"
  /find.html       page titled "Bowser Find Fixture"
  /popups          page titled "Bowser Popup Flood" that calls window.open()
                   8 times a moment after load
  /opened          page titled "Bowser Opened N"
  /search?q=..     page titled "Bowser Search Fixture" that echoes the query
                   (used as a local search engine so no request leaves 127.0.0.1)
  /trust           probes what a site page can reach; reports each result to
                   /report
  /report?item=..&value=..   appends `item=value` to the --report file
  /download/report?n=..      attachment "report final.txt" (a few KiB; `n`
                             only makes each URL distinct, so a repeat visit
                             starts a new download)
  /download/evil             attachment whose suggested name is
                             "../../escape.sh" (path traversal attempt)
  /download/broken           announces 1 MiB, sends 1200 bytes and closes
                             (an interrupted transfer)
  /download/slow             attachment "slow.bin" (64 KiB, dripped slowly)
  /download/medium           attachment "medium.bin" (20 KiB over ~10 s, long
                             enough to overlap a second Bowser starting)
  /perm-geo.html             asks for geolocation on load; reports the outcome
                             to /perm-report as geo=..
  /perm-notify.html          full-viewport button asking for notifications;
                             reports notify=.. to /perm-report
  /perm-iframe.html          the same request from a page that embeds a small
                             same-origin iframe (embedded-frame probe fixture)
  /iframe-child.html         the tiny child document used by that iframe
  /cookie.html?tag=..        reads and sets a test cookie, reporting
                             cookie-<tag>=set|had to /perm-report
  /perm-report?item=..&value=..  appends `item=value` to the --report file
The HTTPS listener only exists to present a self-signed certificate; a page
there must never commit in Bowser.
"""
import argparse
import html
import http.server
import os
import ssl
import threading
import time
import urllib.parse

PAGES = {
    "/target.html": (
        "<title>Bowser Redirect Target</title>"
        "<h1>Bowser Redirect Target</h1>"
        "<p id='a'>alpha beta ALPHA gamma alpha delta.</p>"
        "<p id='b'>second paragraph: alpha once more, then beta beta.</p>"
    ),
    "/find.html": (
        "<title>Bowser Find Fixture</title>"
        "<h1>Bowser Find Fixture</h1>"
        "<p>alpha beta alpha gamma alpha delta</p>"
    ),
    # Permission fixtures. Each page asks for one permission and reports the
    # outcome to /perm-report so the e2e driver can observe it from outside.
    "/perm-geo.html": """<title>Bowser Permission Fixture</title>
<h1>permission fixture: geolocation</h1>
<p id="state">requesting</p>
<script>
function tell(value) {
  document.getElementById('state').textContent = value;
  fetch('/perm-report?item=geo&value=' + encodeURIComponent(value));
}
navigator.geolocation.getCurrentPosition(
  function () { tell('granted'); },
  function (e) { tell('callback-' + (e && e.code)); });
</script>""",
    "/cookie.html": """<title>Bowser Cookie Fixture</title>
<h1>cookie fixture</h1>
<script>
(function () {
  var tag = new URLSearchParams(location.search).get('tag') || 'c';
  var had = document.cookie.indexOf('bowser_e2e=') >= 0;
  if (!had) document.cookie = 'bowser_e2e=1; path=/; max-age=3600';
  fetch('/perm-report?item=cookie-' + encodeURIComponent(tag) + '&value=' + (had ? 'had' : 'set'));
})();
</script>""",
    "/perm-notify.html": """<title>Bowser Notify Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}</style>
<button id="go">ask notifications</button>
<script>
document.getElementById('go').addEventListener('click', function () {
  Notification.requestPermission().then(function (result) {
    fetch('/perm-report?item=notify&value=' + encodeURIComponent(result));
  });
});
</script>""",
    # Same notification request, but the page embeds a same-origin iframe.
    # WebKitGTK reports such a request against the top-level view, so Bowser
    # must refuse it outright instead of showing a prompt for an origin it
    # cannot pin down. The iframe sits above the button in a corner so the
    # driver's centre click still lands on the button.
    "/perm-iframe.html": """<title>Bowser Iframe Notify Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}iframe{position:fixed;right:0;bottom:0;width:72px;height:44px;z-index:5;border:1px solid #444}</style>
<button id="go">ask notifications from a page with an embedded frame</button>
<iframe src="/iframe-child.html" title="embedded child"></iframe>
<script>
document.getElementById('go').addEventListener('click', function () {
  Notification.requestPermission().then(function (result) {
    fetch('/perm-report?item=notify&value=' + encodeURIComponent(result));
  });
});
</script>""",
    "/iframe-child.html": """<title>Bowser Iframe Child</title><p>embedded child frame</p>""",
    # The button covers the whole viewport so the driver can click anywhere
    # in the page: real user gestures are required for window.open() to get
    # past WebKit's popup blocker and reach Bowser's own rate limiter.
    "/popups": """<title>Bowser Popup Flood</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}</style>
<button id="go" onclick="flood()">open 8 popups</button>
<script>
function flood() {
  for (let i = 0; i < 8; i++) {
    try { window.open('/opened?n=' + i); } catch (e) {}
  }
  fetch('/report?item=popups_called&value=8');
}
</script>""",
    "/trust": """<title>Bowser Trust Probe</title>
<pre id="out">running</pre>
<script>
const results = [];
const show = () => { document.getElementById('out').textContent = results.join('\\n'); };
const send = (item, value) =>
  fetch('/report?item=' + encodeURIComponent(item) + '&value=' + encodeURIComponent(String(value)))
    .catch(() => {});
const record = (item, value) => { results.push(item + '=' + value); show(); send(item, value); };
(async () => {
  // The reporting channel itself must work, otherwise a failed fetch below
  // would be indistinguishable from blocked reporting.
  await send('canary', 'ok');
  record('ipc', typeof window.ipc);
  record('recv', typeof window.__bowserReceive);
  record('wry', typeof window.wry);
  record('webkit', typeof window.webkit);
  record('webkit_message_handlers', typeof window.webkit?.messageHandlers);
  try {
    const r = await fetch('browser://newtab/index.html');
    record('fetch_browser', 'loaded-' + r.status);
  } catch (e) {
    record('fetch_browser', 'blocked');
  }
  try {
    const r = await fetch('file:///etc/hostname');
    record('fetch_file', 'loaded-' + r.status);
  } catch (e) {
    record('fetch_file', 'blocked');
  }
  const iframeResult = await new Promise((resolve) => {
    const f = document.createElement('iframe');
    f.style.width = '200px';
    f.style.height = '80px';
    // No load or error event arrives for the chrome scheme inside a site
    // page; the document simply never completes.
    const timer = setTimeout(() => resolve('not-loaded'), 2500);
    f.onload = () => {
      clearTimeout(timer);
      try {
        const text = f.contentDocument && f.contentDocument.body
          ? f.contentDocument.body.innerText.trim().slice(0, 20) : '';
        // Empty text means the document did not render Bowser's asset HTML.
        resolve(text ? 'rendered:' + text : 'blocked');
      } catch (e) {
        resolve('opaque');
      }
    };
    f.onerror = () => { clearTimeout(timer); resolve('blocked'); };
    f.src = 'browser://newtab/index.html';
    document.body.appendChild(f);
  });
  record('iframe_browser', iframeResult);
  await new Promise((r) => setTimeout(r, 300));
  await send('done', 1);
  record('done', 1);
})();
</script>""",
    # --- Phase 4 permission fixtures -------------------------------------
    # Dynamic frame cases: the page starts with an embedded cross-origin
    # frame; the click handler either keeps it, removes it or inserts one
    # before asking for notifications, so the embedded-frame check is
    # exercised for frames that come and go after load.
    #   mode=add     insert a frame, then ask -> must be denied outright
    #   mode=remove  remove the pre-existing frame, then ask -> prompt
    #   mode=nav     ask, then navigate away while the prompt is pending
    #   mode=close   ask and wait (the driver closes the tab while pending)
    "/perm-dynamic.html": """<title>Bowser Dynamic Frame Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}iframe{position:fixed;right:0;bottom:0;width:64px;height:48px;border:0}</style>
<iframe id="pre" src="__LOCALHOST__/iframe-child.html" title="preexisting child"></iframe>
<button id="go">dynamic frame permission fixture</button>
<script>
(function () {
  var mode = new URLSearchParams(location.search).get('mode') || 'add';
  function report(v) { fetch('/perm-report?item=dyn-' + mode + '&value=' + encodeURIComponent(v)); }
  var pre = document.getElementById('pre');
  if (mode !== 'remove' && pre) pre.remove();
  document.getElementById('go').addEventListener('click', function () {
    if (mode === 'remove' && pre) pre.remove();
    if (mode === 'add') {
      var f = document.createElement('iframe');
      f.src = '__LOCALHOST__/iframe-child.html';
      f.style.width = '8px';
      f.style.height = '8px';
      document.body.appendChild(f);
    }
    Notification.requestPermission().then(function (r) { report(r); });
    if (mode === 'nav') {
      setTimeout(function () { location.href = '/target.html'; }, 1200);
    }
  });
})();
</script>""",
    # Cross-origin frame chain: top page on 127.0.0.1 embeds this page from
    # localhost, which itself embeds a 127.0.0.1 frame. The full-viewport
    # button asks for geolocation; the request must be refused without a
    # prompt because the requesting origin cannot be pinned down reliably.
    "/perm-cross-child.html": """<title>Bowser Cross Frame Child</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}iframe{position:fixed;right:0;bottom:0;width:48px;height:36px;border:0}</style>
<button id="go">ask geolocation from a cross-origin nested frame</button>
<iframe src="__BASE__/iframe-child.html" title="nested child"></iframe>
<script>
document.getElementById('go').addEventListener('click', function () {
  function report(v) { fetch('/perm-report?item=geo-frame&value=' + encodeURIComponent(v)); }
  navigator.geolocation.getCurrentPosition(function () { report('granted'); }, function (e) { report('denied-' + (e && e.code)); });
});
</script>""",
    "/perm-cross.html": """<title>Bowser Cross Frame Fixture</title>
<style>html,body{margin:0;height:100%;overflow:hidden}iframe{position:fixed;inset:0;width:100%;height:100%;border:0}</style>
<iframe src="__LOCALHOST__/perm-cross-child.html" title="cross-origin child"></iframe>""",
    # Eight notification requests from one click. WebKitGTK coalesces
    # concurrent Notification permission requests from one page into a single
    # pending prompt and resolves the duplicates as denied at once, so the
    # page can never stack prompts: one waits for an answer, the rest are
    # already refused.
    "/perm-spam.html": """<title>Bowser Permission Spam Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}</style>
<button id="go">ask notifications eight times</button>
<script>
document.getElementById('go').addEventListener('click', function () {
  for (var i = 0; i < 8; i += 1) {
    Notification.requestPermission().then(function (r) {
      fetch('/perm-report?item=spam&value=' + encodeURIComponent(r));
    });
  }
});
</script>""",
    # The click handler asks for notifications and then blocks the page's
    # main thread for several seconds. The safety probe that checks for
    # embedded frames cannot be answered in time and the request must be
    # refused by the deadline instead of being left pending.
    "/perm-busy.html": """<title>Bowser Busy Page Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}</style>
<button id="go">ask notifications while the page is busy</button>
<script>
document.getElementById('go').addEventListener('click', function () {
  Notification.requestPermission().then(function (r) {
    fetch('/perm-report?item=busy&value=' + encodeURIComponent(r));
  });
  // Block straight away (no timer gap): the request has been handed to the
  // browser, but the page's main thread cannot run the safety probe until
  // this loop ends, so the browser has to give up at its own deadline.
  var end = performance.now() + 3800;
  while (performance.now() < end) { /* keep the main thread busy */ }
});
</script>""",
    # Phase 5: ask for notifications and then replace the document.
    #   to=same   navigate to /target.html at once (same origin), before the
    #             asynchronous frame-safety probe can finish
    #   to=reload reload this page at once (same origin, same URL)
    #   to=delay  leave the prompt on screen for 900 ms, then navigate
    # Reports "nav-<mode>=<result>" if the requesting document is still alive
    # to hear the answer, which is not guaranteed.
    "/perm-nav.html": """<title>Bowser Permission Navigation Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}</style>
<button id="go">ask notifications, then replace this page</button>
<script>
(function () {
  var mode = new URLSearchParams(location.search).get('to') || 'same';
  document.getElementById('go').addEventListener('click', function () {
    // In "reload" mode only the first click replaces the page at once; the
    // click on the reloaded document leaves the page alone so a prompt can
    // be answered and reported from it.
    var reloadNow = false;
    if (mode === 'reload') {
      reloadNow = !sessionStorage.getItem('bowser-nav-reloaded');
      if (reloadNow) sessionStorage.setItem('bowser-nav-reloaded', '1');
    }
    Notification.requestPermission().then(function (r) {
      fetch('/perm-report?item=nav-' + mode + '&value=' + encodeURIComponent(r));
    });
    if (mode === 'same') setTimeout(function () { location.href = '/target.html'; }, 0);
    else if (reloadNow) setTimeout(function () { location.reload(); }, 0);
    else if (mode === 'delay') setTimeout(function () { location.href = '/target.html'; }, 900);
  });
})();
</script>""",
    # Phase 5: read the clipboard from a real click. WebKitGTK 2.54 asks the
    # browser for clipboard permission; Bowser must treat that as its own
    # "clipboard" kind (a prompt), not as a generic stored-once permission.
    "/clip.html": """<title>Bowser Clipboard Fixture</title>
<style>html,body{margin:0;height:100%}button{position:fixed;inset:0;width:100%;height:100%;font:20px monospace}</style>
<button id="go">read the clipboard</button>
<script>
document.getElementById('go').addEventListener('click', function () {
  function report(v) { fetch('/perm-report?item=clip&value=' + encodeURIComponent(v)); }
  if (!navigator.clipboard || !navigator.clipboard.readText) { report('unsupported'); return; }
  navigator.clipboard.readText().then(function (t) { report('read-' + t.length); }, function (e) { report('err-' + (e && e.name)); });
});
</script>""",}


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"

    def log_message(self, *args):
        pass

    def reply(self, code, body="", ctype="text/html; charset=utf-8", headers=None):
        data = body.encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        for key, value in (headers or {}).items():
            self.send_header(key, value)
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def download(self, path):
        n = (urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query).get("n") or ["1"])[0]
        if path == "/download/report":
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Disposition", 'attachment; filename="report final.txt"')
            body = (f"bowser download fixture #{n}\n".encode("utf-8") + b"." * 4096)[:4096]
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            self.wfile.flush()
            return
        if path == "/download/evil":
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="../../escape.sh"')
            self.send_header("Content-Length", "20")
            self.end_headers()
            self.wfile.write(b"#!/bin/sh\necho nope\n")
            self.wfile.flush()
            return
        if path == "/download/broken":
            # Promise a megabyte, deliver a little, then hang up: WebKit may
            # report `finished` anyway; Bowser must notice the short file.
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="broken.bin"')
            self.send_header("Content-Length", "1048576")
            self.end_headers()
            try:
                self.wfile.write(b"partial-data" * 100)
                self.wfile.flush()
            except OSError:
                pass
            self.close_connection = True
            return
        if path == "/download/medium":
            total = 20480
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="medium.bin"')
            self.send_header("Content-Length", str(total))
            self.end_headers()
            try:
                for _ in range(0, total, 1024):
                    self.wfile.write(b"m" * 1024)
                    self.wfile.flush()
                    time.sleep(0.5)
            except OSError:
                pass
            self.close_connection = True
            return
        if path == "/download/slow":
            total = 65536
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="slow.bin"')
            self.send_header("Content-Length", str(total))
            self.end_headers()
            try:
                for offset in range(0, total, 1024):
                    self.wfile.write(b"x" * 1024)
                    self.wfile.flush()
                    time.sleep(0.25)
            except OSError:
                pass
            self.close_connection = True
            return
        self.reply(404, "<title>Bowser Fixture 404</title>not found")

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        query = urllib.parse.parse_qs(parsed.query)
        if path == "/redirect":
            self.reply(302, "redirecting", headers={"Location": "/target.html"})
            return
        if path == "/opened":
            n = (query.get("n") or ["?"])[0]
            self.reply(200, f"<title>Bowser Opened {n}</title><h1>opened {n}</h1>")
            return
        if path == "/search":
            q = (query.get("q") or [""])[0]
            self.reply(200, "<title>Bowser Search Fixture</title><h1>search</h1><p id='q'>" + html.escape(q) + "</p>")
            return
        if path == "/report":
            item = (query.get("item") or [""])[0]
            value = (query.get("value") or [""])[0]
            if self.server.report_path and item:
                line = f"{item}={value}\n"
                with self.server.report_lock:
                    with open(self.server.report_path, "a", encoding="utf-8") as fh:
                        fh.write(line)
            self.reply(204)
            return
        if path.startswith("/download/"):
            self.download(path)
            return
        if path == "/perm-report":
            # In-page permission outcomes, written through the report file.
            item = (query.get("item") or [""])[0]
            value = (query.get("value") or [""])[0]
            if self.server.report_path and item:
                with self.server.report_lock:
                    with open(self.server.report_path, "a", encoding="utf-8") as fh:
                        fh.write(f"{item}={value}\n")
            self.reply(204)
            return
        page = PAGES.get(path)
        if page is None:
            self.reply(404, "<title>Bowser Fixture 404</title>not found")
            return
        # Phase 4 fixtures embed a frame on the other loopback name
        # (localhost vs 127.0.0.1) to get a real second origin from one
        # server. The port comes from the request's Host header.
        if "__LOCALHOST__" in page or "__BASE__" in page:
            host = self.headers.get("Host", "")
            port = host.rsplit(":", 1)[1] if ":" in host else "80"
            page = page.replace("__LOCALHOST__", "http://localhost:" + port)
            page = page.replace("__BASE__", "http://127.0.0.1:" + port)
        self.reply(200, "<!doctype html><meta charset='utf-8'>" + page)


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, addr, handler, report_path):
        super().__init__(addr, handler)
        self.report_path = report_path
        self.report_lock = threading.Lock()

    def handle_error(self, request, client_address):
        # TLS handshake failures from the self-signed HTTPS listener are the
        # expected outcome, not a server bug.
        pass


def make_server(port, report_path):
    return Server(("127.0.0.1", port), Handler, report_path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--report", required=True)
    ap.add_argument("--ready", required=True)
    ap.add_argument("--cert")
    ap.add_argument("--key")
    ap.add_argument("--http-port", type=int, default=0)
    ap.add_argument("--https-port", type=int, default=0)
    args = ap.parse_args()

    httpd = make_server(args.http_port, args.report)
    httpsd = None
    if args.cert and args.key:
        httpsd = make_server(args.https_port, args.report)
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(args.cert, args.key)
        # Handshake per connection inside the worker thread would be ideal;
        # wrapping the listening socket is enough here because every client
        # either completes the handshake promptly or fails it promptly.
        httpsd.socket = ctx.wrap_socket(httpsd.socket, server_side=True)

    lines = [f"http={httpd.server_address[1]}"]
    if httpsd is not None:
        lines.append(f"https={httpsd.server_address[1]}")
    tmp = args.ready + ".tmp"
    with open(tmp, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines) + "\n")
    os.replace(tmp, args.ready)

    thread = threading.Thread(target=httpsd.serve_forever, daemon=True) if httpsd else None
    if thread:
        thread.start()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        httpd.server_close()
        if httpsd is not None:
            httpsd.server_close()


if __name__ == "__main__":
    main()
