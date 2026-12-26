#!/usr/bin/env bash
# Altrum end-to-end checks against local fixtures only (no external network).
#
# Requirements: an executable altrum binary (release or debug; override with
# ALTRUM_BIN), python3, openssl, xdotool, and an X11 display. If DISPLAY is
# unset and Xvfb is installed, a private Xvfb server is started; without a
# window manager keyboard focus falls back to `xdotool windowfocus`. xclip is
# used for typing URLs when present (xdotool type otherwise).
#
# Every check drives the real browser binary in a throw-away XDG profile and
# observes only what is externally visible: window title, window count, the
# saved session file and the site web-process count. In-page results (the
# trust probe) are reported back to the fixture server over HTTP.
#
# Usage: tests/e2e/run.sh            (KEEP=1 keeps the temp profile)
set -u

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BIN="${ALTRUM_BIN:-$ROOT/target/release/altrum}"
[ -x "$BIN" ] || BIN="$ROOT/target/debug/altrum"
XD="${XDOTOOL:-xdotool}"

for tool in python3 openssl "$XD"; do
    command -v "$tool" >/dev/null 2>&1 || { echo "missing required tool: $tool" >&2; exit 2; }
done
if [ ! -x "$BIN" ]; then
    echo "altrum binary not found: $BIN (build it or set ALTRUM_BIN)" >&2
    exit 2
fi

TMP="$(mktemp -d "${TMPDIR:-/tmp}/altrum-e2e.XXXXXX")"
REPORT="$TMP/report.txt"
: > "$REPORT"
mkdir -p "$TMP/config" "$TMP/data" "$TMP/home"
PIDS=()
SERVER_PID=""
XVFB_PID=""

cleanup() {
    for pid in "${PIDS[@]:-}"; do
        [ -n "$pid" ] && kill -TERM "$pid" 2>/dev/null
    done
    sleep 0.3
    for pid in "${PIDS[@]:-}"; do
        [ -n "$pid" ] && kill -KILL "$pid" 2>/dev/null
    done
    [ -n "$SERVER_PID" ] && kill "$SERVER_PID" 2>/dev/null
    [ -n "$XVFB_PID" ] && kill "$XVFB_PID" 2>/dev/null
    if [ "${KEEP:-0}" = "1" ]; then
        echo "kept: $TMP"
    else
        rm -rf "$TMP"
    fi
}
trap cleanup EXIT

# --- display ---------------------------------------------------------------
if [ -z "${DISPLAY:-}" ]; then
    # No display given: start a private nested X server. Xvfb is headless;
    # Xephyr is a window on a host display, so it needs one that answers
    # (E2E_HOST_DISPLAY overrides the probe of :0, :1, :2).
    if command -v Xvfb >/dev/null 2>&1; then
        export DISPLAY=":$((50 + RANDOM % 40))"
        Xvfb "$DISPLAY" -screen 0 1280x1024x24 -nolisten tcp > "$TMP/nested-x.log" 2>&1 &
        XVFB_PID=$!
    elif command -v Xephyr >/dev/null 2>&1; then
        HOST="${E2E_HOST_DISPLAY:-}"
        if [ -z "$HOST" ]; then
            for cand in :0 :1 :2; do
                if DISPLAY="$cand" "$XD" getdisplaygeometry >/dev/null 2>&1; then HOST="$cand"; break; fi
            done
        fi
        if [ -z "$HOST" ]; then
            echo "no DISPLAY, Xvfb not installed, and no host X display (:0-:2) for Xephyr" >&2
            exit 2
        fi
        NESTED=":$((50 + RANDOM % 40))"
        DISPLAY="$HOST" Xephyr "$NESTED" -screen 1280x1024x24 -ac -nolisten tcp > "$TMP/nested-x.log" 2>&1 &
        XVFB_PID=$!
        export DISPLAY="$NESTED"
    else
        echo "no DISPLAY and neither Xvfb nor Xephyr available" >&2
        exit 2
    fi
    # Wait until the nested server actually answers before starting clients.
    ready=""
    for _ in $(seq 1 100); do
        if "$XD" getdisplaygeometry >/dev/null 2>&1; then ready=1; break; fi
        kill -0 "$XVFB_PID" 2>/dev/null || break
        sleep 0.1
    done
    if [ -z "$ready" ]; then
        echo "nested X server on $DISPLAY did not start:" >&2
        cat "$TMP/nested-x.log" >&2
        exit 2
    fi
fi

# --- fixture server + self-signed certificate ------------------------------
openssl req -x509 -newkey rsa:2048 -nodes -days 2 \
    -keyout "$TMP/key.pem" -out "$TMP/cert.pem" \
    -subj "/CN=127.0.0.1" -addext "subjectAltName=IP:127.0.0.1" \
    > "$TMP/openssl.log" 2>&1 || { echo "openssl failed" >&2; exit 2; }

python3 "$HERE/server.py" --report "$REPORT" --ready "$TMP/ready" \
    --cert "$TMP/cert.pem" --key "$TMP/key.pem" > "$TMP/server.log" 2>&1 &
SERVER_PID=$!
for _ in $(seq 1 100); do
    [ -s "$TMP/ready" ] && break
    sleep 0.05
done
[ -s "$TMP/ready" ] || { echo "fixture server did not start" >&2; cat "$TMP/server.log" >&2; exit 2; }
HTTP_PORT="$(sed -n 's/^http=//p' "$TMP/ready")"
HTTPS_PORT="$(sed -n 's/^https=//p' "$TMP/ready")"
BASE="http://127.0.0.1:$HTTP_PORT"
SECURE="https://127.0.0.1:$HTTPS_PORT"
SESSION="$TMP/data/altrum/session.json"

# --- reporting helpers -----------------------------------------------------
PASS=0
FAIL=0
ok()  { PASS=$((PASS + 1)); printf 'PASS  %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf 'FAIL  %s%s\n' "$1" "${2:+  [$2]}"; }

# check <name> <command...>: passes when the command exits 0.
check() {
    local name="$1"; shift
    if "$@" >/dev/null 2>&1; then ok "$name"; else bad "$name"; fi
}
# wait_for <timeout-seconds> <command...>: poll until the command succeeds.
wait_for() {
    local timeout="$1"; shift
    local end=$(( $(date +%s) + timeout ))
    while [ "$(date +%s)" -le "$end" ]; do
        if "$@" >/dev/null 2>&1; then return 0; fi
        sleep 0.2
    done
    return 1
}

# --- window helpers --------------------------------------------------------
windows() { "$XD" search --onlyvisible --class '^Altrum$' 2>/dev/null | sort -n; }
# Real browser windows only: tao/wry also maps a tiny helper toplevel.
big_windows() {
    local w size
    for w in $(windows); do
        size="$("$XD" getwindowgeometry --shell "$w" 2>/dev/null | grep -E '^(WIDTH|HEIGHT)=' | cut -d= -f2 | tr '\n' ' ')"
        set -- $size
        if [ "${1:-0}" -ge 400 ] && [ "${2:-0}" -ge 300 ]; then echo "$w"; fi
    done | sort -n
}
win_count() { big_windows | grep -c . ; }
# Window belonging to a specific PID, waiting up to 15 s. `xdotool search
# --pid` is not used: on some X servers (seen with Xephyr) it ignores the pid
# filter and returns every matching window, which would hand back another
# instance's window. The _NET_WM_PID property is compared explicitly instead.
window_of_pid() {
    local pid="$1" w wpid size
    for _ in $(seq 1 150); do
        for w in $(windows); do
            wpid="$("$XD" getwindowpid "$w" 2>/dev/null || true)"
            if [ -z "$wpid" ] && command -v xprop >/dev/null; then
                wpid="$(xprop -id "$w" _NET_WM_PID 2>/dev/null | awk '/ = / {print $NF}')"
            fi
            [ "$wpid" = "$pid" ] || continue
            size="$("$XD" getwindowgeometry --shell "$w" 2>/dev/null | grep -E '^(WIDTH|HEIGHT)=' | cut -d= -f2 | tr '\n' ' ')"
            set -- $size
            if [ "${1:-0}" -ge 400 ] && [ "${2:-0}" -ge 300 ]; then
                echo "$w"
                return 0
            fi
        done
        kill -0 "$pid" 2>/dev/null || return 1
        sleep 0.1
    done
    return 1
}
title_of() { "$XD" getwindowname "$1" 2>/dev/null || true; }
title_is() { [ "$(title_of "$1")" = "$2" ]; }
title_has() { case "$(title_of "$1")" in *"$2"*) return 0 ;; *) return 1 ;; esac; }

focus() {
    # No --sync here: with some window managers it returns before the focus
    # change is visible to synthetic (XTEST) key events. Without a window
    # manager (nested Xephyr/Xvfb) windowactivate fails and windowfocus sets
    # the X input focus directly; the pointer is parked inside the window as
    # well so PointerRoot focus and real mouse events land on it too.
    # Raise first: without a window manager every window maps at the same
    # spot, so a second window (another instance, a private window) would sit
    # on top and real pointer clicks aimed at "$1" would land on it instead.
    "$XD" windowraise "$1" >/dev/null 2>&1 || true
    "$XD" windowactivate "$1" >/dev/null 2>&1 \
        || "$XD" windowfocus "$1" >/dev/null 2>&1 || true
    "$XD" mousemove --window "$1" 640 420 >/dev/null 2>&1 \
        || "$XD" mousemove 640 460 >/dev/null 2>&1 || true
    sleep 0.35
}
press() {
    local win="$1"; shift
    focus "$win"
    "$XD" key --clearmodifiers "$@"
    sleep 0.15
}
type_text() {
    if command -v xclip >/dev/null 2>&1; then
        printf '%s' "$1" | xclip -selection clipboard -i >/dev/null 2>&1
        sleep 0.25
        "$XD" key --clearmodifiers ctrl+v
    else
        "$XD" type --clearmodifiers --delay 25 -- "$1"
    fi
}
goto() {
    local win="$1" url="$2"
    press "$win" ctrl+l
    sleep 0.2
    press "$win" ctrl+a
    type_text "$url"
    sleep 0.2
    "$XD" key --clearmodifiers Return
}

# launch <label>: starts altrum with this test's XDG dirs; sets LAUNCHED_PID
# and NEW_WIN (the browser window whose _NET_WM_PID is that PID).
launch() {
    # Not setsid: the direct child PID is what xdotool matches with --pid, so
    # an unrelated (e.g. leftover) Altrum window on the same display can never
    # be mistaken for this instance.
    XDG_CONFIG_HOME="$TMP/config" XDG_DATA_HOME="$TMP/data" HOME="$TMP/home" \
        XDG_SESSION_TYPE=x11 "$BIN" > "$TMP/altrum-$1.log" 2>&1 < /dev/null &
    local pid=$!
    PIDS+=("$pid")
    LAUNCHED_PID="$pid"
    NEW_WIN="$(window_of_pid "$pid")"
    if [ -n "${E2E_DEBUG:-}" ]; then
        echo "  [debug] launch $1 pid=$pid win=$NEW_WIN wm_pid=$("$XD" getwindowpid "$NEW_WIN" 2>/dev/null) title=[$(title_of "$NEW_WIN")] all=[$(windows | tr '\n' ' ')]" >&2
    fi
    if [ -z "$NEW_WIN" ]; then
        echo "altrum ($1) did not map a window" >&2
        cat "$TMP/altrum-$1.log" >&2
        if [ -n "$XVFB_PID" ] && command -v xwininfo >/dev/null; then
            xwininfo -root -tree >&2
            for w in $(windows); do
                xprop -id "$w" WM_CLASS _NET_WM_PID >&2
                "$XD" getwindowgeometry --shell "$w" >&2
            done
        fi
        return 1
    fi
    focus "$NEW_WIN"
    # Give the embedded chrome page time to finish loading before the first
    # synthetic key press; a key sent to a still-loading WebView is lost.
    sleep 1.8
}

webprocs() { pgrep -P "$1" -f WebKitWebProcess 2>/dev/null | wc -l | tr -d ' '; }
live_tree() { pgrep -P "$1" -f WebKitWebProcess 2>/dev/null | tr '\n' ' '; }

# --- session helpers -------------------------------------------------------
sess_count() {
    python3 -c 'import json,sys
try: print(len(json.load(open(sys.argv[1])).get("tabs", [])))
except Exception: sys.exit(1)' "$SESSION"
}
sess_print() {
    python3 -c 'import json,sys
s=json.load(open(sys.argv[1])); mode=sys.argv[2]; tabs=s.get("tabs", [])
if mode=="count": print(len(tabs))
elif mode=="active":
    a=s.get("active", 0)
    print(tabs[a]["url"] if 0 <= a < len(tabs) else "")
elif mode=="urls": print(" ".join(t["url"] for t in tabs))
elif mode=="titles": print("|".join(t.get("title") or "" for t in tabs))' "$SESSION" "$1"
}
sess_eq() { [ -f "$SESSION" ] && [ "$(sess_print "$1" 2>/dev/null)" = "$2" ]; }
report_grep() { grep -qx "$1" "$REPORT"; }
# Print the effective values of the [privacy] section of a config file, one
# "key=value" per line (spaces removed), so a whole preset can be compared at
# once. Prints nothing when the section is missing.
privacy_section() {
    python3 - "$1" <<'PY'
import re, sys
text = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"^\[privacy\]\n(.*?)(?=^\[|\Z)", text, re.S | re.M)
for line in (m.group(1).splitlines() if m else []):
    line = line.strip()
    if line and not line.startswith("#"):
        print(line.replace(" ", ""))
PY
}
# Wait until the session file has been unchanged for longer than the app's
# 2 s save debounce, i.e. the owning instance has finished writing.
settle_session() {
    local prev cur stable=0
    prev="$(sha256sum "$SESSION" 2>/dev/null)"
    for _ in $(seq 1 40); do
        sleep 0.4
        cur="$(sha256sum "$SESSION" 2>/dev/null)"
        if [ "$cur" = "$prev" ]; then stable=$((stable + 1)); else stable=0; prev="$cur"; fi
        [ "$stable" -ge 6 ] && return 0
    done
    return 1
}
report_has() { grep -q "^$1" "$REPORT"; }

echo "altrum: $BIN"
echo "fixtures: http=$HTTP_PORT https=$HTTPS_PORT (self-signed)"

# ===========================================================================
# Instance 1: navigation, isolation, popups, TLS refusal, crash, session save
# ===========================================================================
if ! launch one; then
    bad "instance 1 window maps"
    exit 1
fi
W1="$NEW_WIN"
P1="$LAUNCHED_PID"
ok "instance 1 window maps"

# 1. Navigation follows a 302 redirect and shows the committed page title.
goto "$W1" "$BASE/redirect"
check "redirect: 302 target commits with its title" wait_for 10 title_is "$W1" "Altrum Redirect Target — altrum"
check "redirect: session records the final URL after debounce" wait_for 6 sess_eq active "$BASE/target.html"

# 2. A site page cannot reach the privileged chrome (IPC, custom protocol,
#    local files); results are reported by the page to the fixture server.
goto "$W1" "$BASE/trust"
check "trust probe: report arrives" wait_for 12 report_grep "done=1"
for item in "canary=ok" "ipc=undefined" "recv=undefined" "wry=undefined" \
            "webkit=undefined" "webkit_message_handlers=undefined" \
            "fetch_browser=blocked" "fetch_file=blocked" \
            "iframe_browser=not-loaded"; do
    check "trust probe: $item" report_grep "$item"
done

# 3. Pop-ups: eight window.open calls yield at most three tabs (POPUP_LIMIT)
#    and never a native window.
WINDOWS_BEFORE="$(win_count)"
goto "$W1" "$BASE/popups"
check "popups: page loads before the click" wait_for 10 title_is "$W1" "Altrum Popup Flood — altrum"
# Real click inside the page (the button fills the site viewport).
focus "$W1"
"$XD" mousemove --window "$W1" 640 480 >/dev/null 2>&1 || "$XD" mousemove 640 520
sleep 0.2
"$XD" click 1
check "popups: all eight window.open calls attempted" wait_for 8 report_grep "popups_called=8"
check "popups: source tab + 3 allowed tabs in saved session" wait_for 8 sess_eq count 4
sleep 1.0
check "popups: no native window created" test "$(win_count)" -eq "$WINDOWS_BEFORE"
check "popups: tab count stays capped at 4" sess_eq count 4
POP_URLS="$(sess_print urls 2>/dev/null)"
case " $POP_URLS " in
    *"/opened?n="*) ok "popups: opened tabs point at the page's /opened URL" ;;
    *) bad "popups: opened tab URLs" "$POP_URLS" ;;
esac
check "popups: exactly three /opened tabs (popup budget)" test "$(sess_print urls 2>/dev/null | grep -o '/opened?n=' | wc -l | tr -d ' ')" -eq 3
# Close the three opened tabs again so later checks start from one site tab.
for _ in 1 2 3; do press "$W1" ctrl+w; sleep 0.5; done
check "popups: closing them leaves chrome + one site web process" wait_for 8 test "$(webprocs "$P1")" -eq 2

# 4. TLS: the HTTPS fixture's self-signed certificate is refused, never
#    bypassed, and the page document never commits.
goto "$W1" "$SECURE/secure.html"
sleep 3
check "tls: self-signed page never commits" bash -c '! "$0" getwindowname "$1" 2>/dev/null | grep -q "Altrum Secure Fixture"' "$XD" "$W1"
check "tls: failed https URL is what the session remembers" wait_for 8 python3 -c '
import json,sys
s=json.load(open(sys.argv[1])); a=s["tabs"][s["active"]]; sys.exit(0 if a["url"]==sys.argv[2] and "Altrum Secure Fixture" not in (a.get("title") or "") else 1)
' "$SESSION" "$SECURE/secure.html"
check "tls: chrome web process still alive after handshake failure" test "$(webprocs "$P1")" -eq 2

# 5. Crash handling: killing the site web process keeps the tab and URL, does
#    not auto-reload, and Ctrl+R recovers with a fresh web process.
goto "$W1" "$BASE/target.html"
check "crash: page loaded before kill" wait_for 10 title_is "$W1" "Altrum Redirect Target — altrum"
check "crash: two web processes (chrome + site) before kill" wait_for 5 test "$(webprocs "$P1")" -eq 2
SITE_PROC="$(pgrep -P "$P1" -f WebKitWebProcess | sort -n | tail -1)"
kill -9 "$SITE_PROC" 2>/dev/null
check "crash: dead site web process is noticed" wait_for 5 test "$(webprocs "$P1")" -eq 1
sleep 1.5
check "crash: no automatic reload (still one web process)" test "$(webprocs "$P1")" -eq 1
check "crash: tab title and URL are kept" title_is "$W1" "Altrum Redirect Target — altrum"
press "$W1" ctrl+r
check "crash: Ctrl+R starts a new site web process" wait_for 8 test "$(webprocs "$P1")" -eq 2
check "crash: reloaded page keeps its title" wait_for 8 title_is "$W1" "Altrum Redirect Target — altrum"

# 6. Session file properties.
check "session: version 1" test "$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$SESSION")" = "1"
check "session: owner-only file permissions (600)" test "$(stat -c '%a' "$SESSION")" = "600"
check "session: owner-only directory permissions (700)" test "$(stat -c '%a' "$TMP/data/altrum")" = "700"
check "session: no temp files left behind" bash -c '! ls "$0"/altrum/session.json.tmp.* >/dev/null 2>&1' "$TMP/data"
check "session: lock file exists while running" test -f "$TMP/data/altrum/session.json.lock"

# ===========================================================================
# Instance 2: restoration of the saved session
# ===========================================================================
kill -TERM "$P1" 2>/dev/null
wait_for 5 bash -c '! kill -0 "$0" 2>/dev/null' "$P1"
check "restore: active URL persisted across shutdown" sess_eq active "$BASE/target.html"

if ! launch two; then
    bad "instance 2 window maps"
    exit 1
fi
W2="$NEW_WIN"
P2="$LAUNCHED_PID"
check "restore: window title comes from the restored tab" wait_for 10 title_is "$W2" "Altrum Redirect Target — altrum"
check "restore: restored session still has the same active URL" sess_eq active "$BASE/target.html"
# Let the restorer finish its own debounced save (page title etc.) before
# using the file as the reference the read-only instance must not change.
settle_session

# ===========================================================================
# Instance 3: a second instance on the same profile is read-only
# ===========================================================================
if ! launch three; then
    bad "instance 3 window maps"
    exit 1
fi
W3="$NEW_WIN"
P3="$LAUNCHED_PID"
ok "instance 3: second window maps while first is running"
if [ -n "${E2E_DEBUG:-}" ]; then
    echo "  [debug] P2=$P2 W2=$W2 wm_pid=$("$XD" getwindowpid "$W2" 2>/dev/null) title=[$(title_of "$W2")]" >&2
    echo "  [debug] P3=$P3 W3=$W3 wm_pid=$("$XD" getwindowpid "$W3" 2>/dev/null) title=[$(title_of "$W3")]" >&2
    if flock -n "$TMP/data/altrum/session.json.lock" -c true 2>/dev/null; then echo "  [debug] lock: FREE" >&2; else echo "  [debug] lock: HELD" >&2; fi
fi
goto "$W3" "$BASE/find.html"
check "concurrent: second instance browses normally" wait_for 8 title_is "$W3" "Altrum Find Fixture — altrum"
# Give a (wrongly writable) second instance ample time to pass its 2 s save
# debounce, then check the file still belongs to the lock holder. Byte
# equality is not used because the holder itself may legitimately rewrite
# the same session (canonical formatting, title refresh) at any time.
sleep 4
check "concurrent: read-only instance's tab never reaches the session file" bash -c '! grep -q "find.html" "$0"' "$SESSION"
check "concurrent: session still holds the lock holder's tab only" sess_eq count 1
check "concurrent: active URL is still the lock holder's tab" sess_eq active "$BASE/target.html"
kill -TERM "$P3" 2>/dev/null
wait_for 5 bash -c '! kill -0 "$0" 2>/dev/null' "$P3"
sleep 2.5
check "concurrent: closing the read-only instance leaves session untouched" bash -c '! grep -q "find.html" "$0"' "$SESSION"
check "concurrent: lock holder still running" kill -0 "$P2"

kill -TERM "$P2" 2>/dev/null
wait_for 5 bash -c '! kill -0 "$0" 2>/dev/null' "$P2"
sleep 0.8
check "concurrent: lock holder's tab survives its shutdown" sess_eq active "$BASE/target.html"
check "concurrent: nothing from the read-only instance was saved on exit" bash -c '! grep -q "find.html" "$0"' "$SESSION"

# ===========================================================================
# Instance 4: a session written by a newer Altrum is left untouched
# ===========================================================================
FUTURE='{"version": 99, "tabs": [{"url": "https://example.invalid/"}]}'
printf '%s' "$FUTURE" > "$SESSION"
if ! launch four; then
    bad "instance 4 window maps"
    exit 1
fi
W4="$NEW_WIN"
P4="$LAUNCHED_PID"
check "newer session: starts with a fresh new-tab window" wait_for 8 title_is "$W4" "altrum"
goto "$W4" "$BASE/target.html"
check "newer session: browsing still works in the fresh window" wait_for 10 title_is "$W4" "Altrum Redirect Target — altrum"
sleep 3.5
check "newer session: incompatible file is byte-for-byte untouched" test "$(cat "$SESSION")" = "$FUTURE"
check "newer session: no backup rename of the incompatible file" test ! -e "$SESSION.invalid"
kill -TERM "$P4" 2>/dev/null
wait_for 5 bash -c '! kill -0 "$0" 2>/dev/null' "$P4"
sleep 0.5
check "newer session: still untouched after the window is gone" test "$(cat "$SESSION")" = "$FUTURE"

# ===========================================================================
# Instances 5 and 6: malformed files are moved aside; backups never clobbered
# ===========================================================================
BAD1='{"version": 1, "tabs": [ truncated'
printf '%s' "$BAD1" > "$SESSION"
if ! launch five; then
    bad "instance 5 window maps"
    exit 1
fi
W5="$NEW_WIN"
P5="$LAUNCHED_PID"
check "malformed session: starts with a fresh new-tab window" wait_for 8 title_is "$W5" "altrum"
check "malformed session: first bad file moved to session.json.invalid" wait_for 6 bash -c 'grep -q "truncated" "$0/altrum/session.json.invalid"' "$TMP/data"
check "malformed session: .invalid keeps the exact bad bytes" test "$(cat "$SESSION.invalid" 2>/dev/null)" = "$BAD1"
kill -TERM "$P5" 2>/dev/null
wait_for 5 bash -c '! kill -0 "$0" 2>/dev/null' "$P5"
sleep 0.3

BAD2='not json at all #2'
printf '%s' "$BAD2" > "$SESSION"
if ! launch six; then
    bad "instance 6 window maps"
    exit 1
fi
W6="$NEW_WIN"
P6="$LAUNCHED_PID"
check "malformed session again: fresh new-tab window" wait_for 8 title_is "$W6" "altrum"
check "malformed session again: second bad file moved to session.json.invalid.1" wait_for 6 bash -c 'grep -q "#2" "$0/altrum/session.json.invalid.1"' "$TMP/data"
check "malformed session again: existing session.json.invalid is preserved" test "$(cat "$SESSION.invalid" 2>/dev/null)" = "$BAD1"
kill -TERM "$P6" 2>/dev/null
wait_for 5 bash -c '! kill -0 "$0" 2>/dev/null' "$P6"

# ===========================================================================
# Phase 2 helpers: extra profile roots, palette, native dialogs, SQLite probes
# ===========================================================================
# launch_at <root> <label>: like launch, but with the XDG dirs under <root>.
launch_at() {
    local root="$1" label="$2" pid
    XDG_CONFIG_HOME="$root/config" XDG_DATA_HOME="$root/data" HOME="$root/home" \
        XDG_SESSION_TYPE=x11 "$BIN" > "$root/altrum-$label.log" 2>&1 < /dev/null &
    pid=$!
    PIDS+=("$pid")
    LAUNCHED_PID="$pid"
    NEW_WIN="$(window_of_pid "$pid")"
    if [ -z "$NEW_WIN" ]; then
        echo "altrum ($label) did not map a window" >&2
        cat "$root/altrum-$label.log" >&2
        return 1
    fi
    focus "$NEW_WIN"
    sleep 1.8
}

stop_altrum() {
    kill -TERM "$1" 2>/dev/null
    wait_for 6 bash -c '! kill -0 "$0" 2>/dev/null' "$1"
    sleep 0.5
}

# palette_run <win> <text>: Ctrl+Shift+P, filter and run the first match.
palette_run() {
    press "$1" ctrl+shift+p
    sleep 0.4
    "$XD" type --clearmodifiers --delay 20 -- "$2"
    sleep 0.5
    "$XD" key --clearmodifiers Return
    sleep 0.6
}

# palette_run_confirm <win> <text>: for destructive palette entries. The
# first Enter arms the entry ("confirm: ... — press Enter again"), the second
# one really runs it.
palette_run_confirm() {
    press "$1" ctrl+shift+p
    sleep 0.4
    "$XD" type --clearmodifiers --delay 20 -- "$2"
    sleep 0.5
    "$XD" key --clearmodifiers Return
    sleep 0.5
    "$XD" key --clearmodifiers Return
    sleep 0.6
}

# sqlite_val <db> <sql>: print the rows of one query, tab separated.
sqlite_val() {
    python3 - "$1" "$2" <<'PY'
import sqlite3, sys
try:
    con = sqlite3.connect(sys.argv[1], timeout=10)
    rows = con.execute(sys.argv[2]).fetchall()
    con.close()
    print("\n".join("\t".join("" if v is None else str(v) for v in row) for row in rows))
except Exception as exc:
    print(f"sqlite-error: {exc}")
PY
}

# sqlite_is <db> <sql> <expected>: equality test re-evaluated on every poll
# (a bare `test "$(sqlite_val ...)"` would be expanded once, before waiting).
sqlite_is() {
    [ "$(sqlite_val "$1" "$2")" = "$3" ]
}

# sqlite_exec <db> <sql>: run one write statement (only between instances).
sqlite_exec() {
    python3 - "$1" "$2" <<'PY'
import sqlite3, sys
con = sqlite3.connect(sys.argv[1], timeout=10)
con.execute(sys.argv[2])
con.commit()
con.close()
PY
}

# dialog_ready <title>: wait for a visible native dialog and print its id.
dialog_ready() {
    local name="$1" dw
    for _ in $(seq 1 50); do
        dw="$("$XD" search --onlyvisible --name "$name" 2>/dev/null | head -1)"
        if [ -n "$dw" ]; then printf '%s\n' "$dw"; return 0; fi
        sleep 0.2
    done
    return 1
}

# import_via_dialog <win>: palette -> "Import bookmarks" chooser. In the
# chooser the app data folder "webkit/" is the first row (~84 px) and the
# first file alphabetically ("00-import.html") the second row (~108 px, 24 px
# rows); the accept button sits about 45 px from the right and 22 px from
# the bottom edge of the dialog window. Relative window coordinates are used
# so the dialog's absolute position or the desktop size do not matter.
import_via_dialog() {
    palette_run "$1" "import bookmarks"
    local dw geo left
    dw="$(dialog_ready 'Import bookmarks')" || return 1
    geo="$("$XD" getwindowgeometry --shell "$dw" 2>/dev/null)" || return 1
    eval "$geo"
    "$XD" mousemove --window "$dw" 205 108 click 1
    sleep 0.5
    "$XD" mousemove --window "$dw" $((WIDTH - 45)) $((HEIGHT - 22)) click 1
    sleep 0.9
    if left="$(dialog_ready 'Import bookmarks')"; then
        # Still open (click missed): close it so a retry starts cleanly.
        "$XD" windowfocus "$left" >/dev/null 2>&1 || true
        "$XD" key --clearmodifiers Escape
        sleep 0.5
        return 1
    fi
    return 0
}

P2ROOT="$TMP/p2"
P2CONF="$P2ROOT/config"
P2DATA="$P2ROOT/data"
P2HOME="$P2ROOT/home"
P2DL="$P2ROOT/dl"
P2APPDATA="$P2DATA/altrum"
P2DB="$P2APPDATA/altrum.db"
P2CFG="$P2CONF/altrum/config.toml"
P2EXPORT="$P2APPDATA/bookmarks.html"
mkdir -p "$P2CONF/altrum" "$P2DATA" "$P2HOME"

# ===========================================================================
# Phase 2, instance A: fresh database, history, internal pages, bookmarks,
# HTML import/export, command palette themes and history clearing
# ===========================================================================
if ! launch_at "$P2ROOT" p2a; then
    bad "p2a: instance A window maps"
    exit 1
fi
WA="$NEW_WIN"
PA="$LAUNCHED_PID"
check "p2a: launch shows the new-tab page" wait_for 6 title_is "$WA" "altrum"
check "store: database created in the data directory" wait_for 10 test -f "$P2DB"
check "store: schema version is user_version 2" test "$(sqlite_val "$P2DB" 'PRAGMA user_version')" = "2"
check "store: tables are bookmarks, downloads, history, instances, meta and permissions" test \
    "$(sqlite_val "$P2DB" "SELECT group_concat(name, ',') FROM (SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name)")" = \
    "bookmarks,downloads,history,instances,meta,permissions"
check "store: database file is owner-only (600)" test "$(stat -c '%a' "$P2DB")" = "600"
check "store: data directory is owner-only (700)" test "$(stat -c '%a' "$P2APPDATA")" = "700"

# History: a direct visit, a 302 redirect to the same page, a second page,
# the same page with credentials in the URL, and a failed HTTPS navigation.
goto "$WA" "$BASE/target.html"
check "history: target page commits" wait_for 10 title_is "$WA" "Altrum Redirect Target — altrum"
sleep 0.8
goto "$WA" "$BASE/redirect"
check "history: redirect target commits" wait_for 10 title_is "$WA" "Altrum Redirect Target — altrum"
sleep 1.2
goto "$WA" "$BASE/find.html"
check "history: second page commits" wait_for 10 title_is "$WA" "Altrum Find Fixture — altrum"
sleep 0.8
goto "$WA" "http://alice:secret@127.0.0.1:$HTTP_PORT/target.html"
check "history: URL with credentials still loads" wait_for 10 title_is "$WA" "Altrum Redirect Target — altrum"
sleep 1.0
goto "$WA" "$SECURE/secure.html"
sleep 2.5
check "history: visits merge into one row with visit count 3" wait_for 10 sqlite_is "$P2DB" "SELECT visit_count FROM history WHERE url = '$BASE/target.html'" \
        "3"
check "history: second row keeps its page title" test \
    "$(sqlite_val "$P2DB" "SELECT title FROM history WHERE url = '$BASE/find.html'")" = "Altrum Find Fixture"
check "history: failed TLS page is not recorded (exactly 2 rows)" wait_for 6 sqlite_is "$P2DB" 'SELECT count(*) FROM history' \
        "2"
check "history: no https, internal or empty-title rows" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) FROM history WHERE url LIKE 'https:%' OR url LIKE 'browser:%' OR title = ''")" = "0"
check "history: credentials never reach the database" bash -c '! cat "$0" "$0-wal" 2>/dev/null | grep -aq "alice:secret"' "$P2DB"

# Internal pages through their keyboard shortcuts and addresses.
press "$WA" ctrl+h
check "internal pages: Ctrl+H opens history" wait_for 6 title_is "$WA" "history — altrum"
press "$WA" ctrl+shift+o
check "internal pages: Ctrl+Shift+O opens bookmarks" wait_for 6 title_is "$WA" "bookmarks — altrum"
press "$WA" ctrl+j
check "internal pages: Ctrl+J opens downloads" wait_for 6 title_is "$WA" "downloads — altrum"
goto "$WA" "browser://settings"
check "internal pages: browser://settings opens settings" wait_for 6 title_is "$WA" "settings — altrum"
goto "$WA" "browser://about"
check "internal pages: browser://about opens about" wait_for 6 title_is "$WA" "about — altrum"

# Bookmarks: Ctrl+D opens the editor pre-filled from the active page. The
# title field is focused with its text selected; Tab moves url -> folder ->
# tags, Enter submits.
goto "$WA" "$BASE/target.html"
check "bookmarks: back on a site page for bookmarking" wait_for 10 title_is "$WA" "Altrum Redirect Target — altrum"
press "$WA" ctrl+d
sleep 0.7
"$XD" type --clearmodifiers --delay 20 -- "E2E Bookmark"
sleep 0.2
press "$WA" Tab
press "$WA" Tab
"$XD" type --clearmodifiers --delay 20 -- "Work/Docs"
sleep 0.2
press "$WA" Tab
"$XD" type --clearmodifiers --delay 20 -- "fixture, test"
sleep 0.2
"$XD" key --clearmodifiers Return
check "bookmarks: Ctrl+D editor saves title, folder and tags" wait_for 8 sqlite_is "$P2DB" "SELECT title || '|' || folder || '|' || tags || '|' || url FROM bookmarks" \
        "E2E Bookmark|Work/Docs|fixture test|$BASE/target.html"
press "$WA" ctrl+d
sleep 0.7
press "$WA" Escape
sleep 0.4
check "bookmarks: Ctrl+D on a saved URL edits instead of duplicating" test \
    "$(sqlite_val "$P2DB" 'SELECT count(*) FROM bookmarks')" = "1"
press "$WA" ctrl+d
sleep 0.7
"$XD" type --clearmodifiers --delay 20 -- "E2E Bookmark Edited"
sleep 0.2
"$XD" key --clearmodifiers Return
check "bookmarks: editing updates the title and keeps the single row" wait_for 8 sqlite_is "$P2DB" "SELECT count(*) || '|' || title || '|' || folder || '|' || tags FROM bookmarks" \
        "1|E2E Bookmark Edited|Work/Docs|fixture test"

# Export through the command palette to $XDG_DATA_HOME/altrum/bookmarks.html.
palette_run "$WA" "export bookmarks"
sleep 0.6
check "bookmarks: palette export writes bookmarks.html" wait_for 6 test -f "$P2EXPORT"
check "bookmarks: export file is owner-only (600)" test "$(stat -c '%a' "$P2EXPORT")" = "600"
check "bookmarks: export uses the Netscape bookmark format" bash -c '
    f="$0"; base="$1"
    grep -q "<!DOCTYPE NETSCAPE-Bookmark-file-1>" "$f" &&
    grep -q "<H3>Work</H3>" "$f" && grep -q "<H3>Docs</H3>" "$f" &&
    grep -q "HREF=\"$base/target.html\"" "$f" &&
    grep -q "TAGS=\"fixture,test\"" "$f" &&
    grep -q ">E2E Bookmark Edited</A>" "$f"' "$P2EXPORT" "$BASE"

# Import: the chooser opens in the app data directory. The import file is
# named to sort as the first *file* there ("webkit/" is the only folder).
cat > "$P2APPDATA/00-import.html" <<EOF
<!DOCTYPE NETSCAPE-Bookmark-file-1>
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks</H1>
<DL><p>
    <DT><H3 ADD_DATE="1">Imported</H3>
    <DL><p>
        <DT><H3>Nested</H3>
        <DL><p>
            <DT><A HREF="$BASE/imported-a.html" ADD_DATE="1700000000" TAGS="alpha,beta">Imported A</A>
            <DT><A HREF="$BASE/target.html" ADD_DATE="1700000000">Duplicate Target</A>
        </DL><p>
    </DL><p>
    <DT><A HREF="$BASE/imported-b.html">Imported B</A>
</DL><p>
EOF
IMPORTED=0
for _ in 1 2 3; do
    if import_via_dialog "$WA"; then
        if wait_for 4 sqlite_is "$P2DB" "SELECT count(*) FROM bookmarks WHERE url = '$BASE/imported-a.html'" "1"; then
            IMPORTED=1
            break
        fi
    fi
    sleep 0.5
done
check "bookmarks: palette import reads the chosen Netscape HTML file" test "$IMPORTED" = "1"
check "bookmarks: nested folders and tags survive the import" test \
    "$(sqlite_val "$P2DB" "SELECT folder || '|' || tags || '|' || title FROM bookmarks WHERE url = '$BASE/imported-a.html'")" = \
    "Imported/Nested|alpha beta|Imported A"
check "bookmarks: second imported link is present" test \
    "$(sqlite_val "$P2DB" "SELECT title FROM bookmarks WHERE url = '$BASE/imported-b.html'")" = "Imported B"
check "bookmarks: duplicate URL in the import file is skipped (3 rows, one target)" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) || '|' || sum(url = '$BASE/target.html') FROM bookmarks")" = "3|1"

# Command palette: theme entries apply immediately and persist atomically.
palette_run "$WA" "theme: mono"
sleep 0.6
check "palette: theme entry rewrites config.toml with the chosen theme" wait_for 6 bash -c 'grep -qx "name = \"mono\"" "$0"' "$P2CFG"
check "config: saved config.toml is owner-only (600)" test "$(stat -c '%a' "$P2CFG")" = "600"
palette_run_confirm "$WA" "restore default settings"
sleep 0.6
check "palette: restore default settings writes the default theme back" wait_for 6 bash -c 'grep -qx "name = \"carbon\"" "$0"' "$P2CFG"
palette_run "$WA" "theme: amber"
sleep 0.6
check "palette: a second theme change persists again" wait_for 6 bash -c 'grep -qx "name = \"amber\"" "$0"' "$P2CFG"

# Clear all history from the palette: the first Enter only arms the
# destructive entry, the second one clears.
press "$WA" ctrl+shift+p
sleep 0.4
"$XD" type --clearmodifiers --delay 20 -- "clear all history"
sleep 0.5
"$XD" key --clearmodifiers Return
sleep 0.6
check "palette: destructive entry needs a second Enter (history kept after arming)" test \
    "$(sqlite_val "$P2DB" 'SELECT count(*) FROM history')" != "0"
"$XD" key --clearmodifiers Return
sleep 0.6
check "palette: clear all history empties the history table after confirmation" wait_for 8 sqlite_is "$P2DB" 'SELECT count(*) FROM history' \
        "0"
stop_altrum "$PA"

# ===========================================================================
# Phase 2, instance B: pre-written config (invalid value, keybinding
# overrides with a conflict, silent downloads), palette preserves valid keys
# ===========================================================================
rm -f "$P2APPDATA/session.json"
cat > "$P2CFG" <<EOF
[theme]
name = "phosphor"

[typography]
size = 99

[downloads]
dir = "$P2DL"
ask = false

[keybindings]
about = ["F2"]
bookmarks = ["Ctrl+D"]
history = ["F3"]
EOF
chmod 600 "$P2CFG"

if ! launch_at "$P2ROOT" p2b; then
    bad "p2b: instance B window maps"
    exit 1
fi
WB="$NEW_WIN"
PB="$LAUNCHED_PID"
check "config: loading does not rewrite the file (invalid size 99 still on disk)" bash -c 'grep -qx "size = 99" "$0"' "$P2CFG"
press "$WB" F2
check "keybindings: F2 reaches About Altrum from config.toml" wait_for 6 title_is "$WB" "about — altrum"
press "$WB" ctrl+h
sleep 0.9
check "keybindings: Ctrl+H is released after history was rebound to F3" title_is "$WB" "about — altrum"
press "$WB" F3
check "keybindings: F3 (configured alternative) opens history" wait_for 6 title_is "$WB" "history — altrum"
press "$WB" F2
check "keybindings: F2 returns to About" wait_for 6 title_is "$WB" "about — altrum"
goto "$WB" "$BASE/target.html"
check "keybindings: site page loaded for the conflict check" wait_for 10 title_is "$WB" "Altrum Redirect Target — altrum"
press "$WB" ctrl+d
check "keybindings: bookmarks bound to Ctrl+D wins over the default bookmark action" wait_for 6 title_is "$WB" "bookmarks — altrum"
check "keybindings: conflicting default action did not create or edit a bookmark (still 3)" test \
    "$(sqlite_val "$P2DB" 'SELECT count(*) FROM bookmarks')" = "3"

# A palette theme change rewrites the whole config: the invalid size is
# replaced by the validated 13 while the valid custom values are kept.
palette_run "$WB" "theme: amber"
sleep 0.6
check "config: palette change stores the validated theme" wait_for 6 bash -c 'grep -qx "name = \"amber\"" "$0"' "$P2CFG"
check "config: invalid size 99 is rewritten as the valid default 13" bash -c 'grep -qx "size = 13" "$0" && ! grep -qx "size = 99" "$0"' "$P2CFG"
check "config: valid download settings survive the rewrite" bash -c 'grep -qx "dir = \"$1\"" "$0" && grep -qx "ask = false" "$0"' "$P2CFG" "$P2DL"
check "config: valid keybinding overrides survive the rewrite" bash -c '
    grep -qx "about = \[\"F2\"\]" "$0" && grep -qx "bookmarks = \[\"Ctrl+D\"\]" "$0" && grep -qx "history = \[\"F3\"\]" "$0"' "$P2CFG"

# Downloads with ask=false: silent destination in the configured folder.
goto "$WB" "$BASE/download/report?n=1"
check "downloads: first attachment completes in the configured directory" wait_for 12 sqlite_is "$P2DB" "SELECT state || '|' || filename || '|' || bytes_received || '|' || bytes_total FROM downloads WHERE url LIKE '%/download/report?n=1'" \
        "completed|report final.txt|4096|4096"
check "downloads: saved file keeps the server's suggested name" test -f "$P2DL/report final.txt"
check "downloads: saved file has the full body (4096 bytes)" test "$(stat -c '%s' "$P2DL/report final.txt")" = "4096"
goto "$WB" "$BASE/download/report?n=2"
check "downloads: a second file with the same name is saved beside it" wait_for 12 test -f "$P2DL/report final (1).txt"
check "downloads: collision row records the renamed file" wait_for 6 sqlite_is "$P2DB" "SELECT state || '|' || filename FROM downloads WHERE url LIKE '%/download/report?n=2'" \
        "completed|report final (1).txt"

goto "$WB" "$BASE/download/evil"
check "downloads: traversal name is reduced to its final component" wait_for 12 sqlite_is "$P2DB" "SELECT state || '|' || filename || '|' || path FROM downloads WHERE url LIKE '%/download/evil'" \
        "completed|escape.sh|$P2DL/escape.sh"
check "downloads: the file exists only inside the download directory" test \
    "$(find "$P2ROOT" -name 'escape.sh' 2>/dev/null | tr '\n' ' ')" = "$P2DL/escape.sh "

goto "$WB" "$BASE/download/broken"
check "downloads: truncated transfer is recorded as failed" wait_for 14 sqlite_is "$P2DB" "SELECT state || '|' || filename FROM downloads WHERE url LIKE '%/download/broken'" \
        "failed|broken.bin"
check "downloads: failure reason names the missing bytes" test \
    "$(sqlite_val "$P2DB" "SELECT reason FROM downloads WHERE url LIKE '%/download/broken'")" = \
    "transfer interrupted: received 1200 of 1048576 bytes"
check "downloads: partial file is removed after a broken transfer" test ! -e "$P2DL/broken.bin"

goto "$WB" "$BASE/download/slow"
sleep 1.2
press "$WB" ctrl+j
check "downloads: Ctrl+J shows the downloads page while a transfer runs" wait_for 6 title_is "$WB" "downloads — altrum"
sleep 0.6
# Download rows are newest first, so the running transfer is the first row;
# its [cancel] control is the only button on the row (the next two columns
# hold [open] and [folder] only once a file has completed).
"$XD" mousemove --window "$WB" 1120 183 click 1
check "downloads: cancel button stops the active transfer" wait_for 8 sqlite_is "$P2DB" "SELECT state || '|' || reason || '|' || filename FROM downloads WHERE url LIKE '%/download/slow'" \
        "cancelled|cancelled|slow.bin"
check "downloads: cancelled transfer deletes its partial file" test ! -e "$P2DL/slow.bin"
check "downloads: no transfer is left active and five rows remain" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) || '|' || sum(state = 'downloading') FROM downloads")" = "5|0"
check "downloads: the download directory holds only the three finished files" test \
    "$(ls -1 "$P2DL" | sort | tr '\n' '|')" = "escape.sh|report final (1).txt|report final.txt|"
stop_altrum "$PB"

# ===========================================================================
# Phase 2, instance C: a corrupt database is kept as .invalid and replaced
# ===========================================================================
rm -f "$P2DB" "$P2DB-wal" "$P2DB-shm" "$P2DB.invalid"* "$P2DATA/altrum/session.json"
printf 'this is not a SQLite database: corrupt fixture bytes\n' > "$P2DB"
CORRUPT_SHA="$(sha256sum "$P2DB" | cut -d' ' -f1)"
if ! launch_at "$P2ROOT" p2c; then
    bad "p2c: instance C window maps"
    exit 1
fi
WC="$NEW_WIN"
PC="$LAUNCHED_PID"
check "corrupt database: the bad file is moved to altrum.db.invalid" wait_for 10 test -f "$P2DB.invalid"
check "corrupt database: .invalid keeps the exact original bytes" test "$(sha256sum "$P2DB.invalid" | cut -d' ' -f1)" = "$CORRUPT_SHA"
check "corrupt database: a fresh valid database takes its place" wait_for 8 sqlite_is "$P2DB" 'PRAGMA user_version' "2"
check "corrupt database: fresh database has the full schema" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('history','bookmarks','downloads','instances','meta','permissions')")" = "6"
check "corrupt database: recovery starts on the new-tab page" title_is "$WC" "altrum"
goto "$WC" "$BASE/target.html"
check "corrupt database: browsing works on the recovered profile" wait_for 10 title_is "$WC" "Altrum Redirect Target — altrum"
check "corrupt database: new history is recorded in the fresh database" wait_for 8 sqlite_is "$P2DB" "SELECT count(*) FROM history WHERE url = '$BASE/target.html'" \
        "1"
check "corrupt database: fresh database file is owner-only (600)" test "$(stat -c '%a' "$P2DB")" = "600"
stop_altrum "$PC"

# Checkpoint instance C's database into one file for the next checks.
python3 - "$P2DB" <<'PY'
import sqlite3, sys
con = sqlite3.connect(sys.argv[1], timeout=10)
con.execute("PRAGMA wal_checkpoint(TRUNCATE)")
con.close()
PY
cp "$P2DB" "$P2DB.keep"

# ===========================================================================
# Phase 2, instance D: a database from a newer Altrum is left untouched
# ===========================================================================
rm -f "$P2DB" "$P2DB-wal" "$P2DB-shm" "$P2DATA/altrum/session.json"
python3 - "$P2DB" <<'PY'
import sqlite3, sys
con = sqlite3.connect(sys.argv[1])
con.execute("PRAGMA user_version = 99")
con.execute("CREATE TABLE future_data (id INTEGER PRIMARY KEY, value TEXT)")
con.execute("INSERT INTO future_data (value) VALUES ('written by a newer Altrum')")
con.commit()
con.close()
PY
FUTURE_SHA="$(sha256sum "$P2DB" | cut -d' ' -f1)"
if ! launch_at "$P2ROOT" p2d; then
    bad "p2d: instance D window maps"
    exit 1
fi
WD="$NEW_WIN"
PD="$LAUNCHED_PID"
check "newer database: browser starts on the new-tab page" wait_for 6 title_is "$WD" "altrum"
goto "$WD" "$BASE/target.html"
check "newer database: browsing still works without persistence" wait_for 10 title_is "$WD" "Altrum Redirect Target — altrum"
sleep 1.0
check "newer database: incompatible file is byte-for-byte untouched" test "$(sha256sum "$P2DB" | cut -d' ' -f1)" = "$FUTURE_SHA"
check "newer database: no backup rename is made next to it" test ! -e "$P2DB.invalid.1"
check "newer database: the old corrupt backup is still intact" test "$(sha256sum "$P2DB.invalid" | cut -d' ' -f1)" = "$CORRUPT_SHA"
stop_altrum "$PD"
check "newer database: still untouched after the window is gone" test "$(sha256sum "$P2DB" | cut -d' ' -f1)" = "$FUTURE_SHA"

# ===========================================================================
# Phase 2, instance E: history retention pruning and disabled recording
# ===========================================================================
rm -f "$P2DB" "$P2DB-wal" "$P2DB-shm" "$P2DATA/altrum/session.json"
cp "$P2DB.keep" "$P2DB"
python3 - "$P2CFG" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
text = re.sub(r"(?m)^enabled = true$", "enabled = false", text)
text = re.sub(r"(?m)^retention_days = 90$", "retention_days = 1", text)
open(path, "w", encoding="utf-8").write(text)
PY
OLD_TS=$(( $(date +%s) - 5 * 86400 ))
sqlite_exec "$P2DB" "INSERT INTO history (url, title, visit_count, first_visit, last_visit, scope) VALUES ('http://old.example/', 'Old Visit', 1, $OLD_TS, $OLD_TS, 'normal')"
check "retention: seeded database has the old row and the fresh row" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) || '|' || sum(url = 'http://old.example/') FROM history")" = "2|1"
if ! launch_at "$P2ROOT" p2e; then
    bad "p2e: instance E window maps"
    exit 1
fi
WE="$NEW_WIN"
PE="$LAUNCHED_PID"
check "retention: startup removes the row older than retention_days" wait_for 8 sqlite_is "$P2DB" "SELECT count(*) FROM history WHERE url = 'http://old.example/'" \
        "0"
check "retention: the fresh row is kept" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) FROM history WHERE url = '$BASE/target.html'")" = "1"
goto "$WE" "$BASE/find.html"
check "history disabled: browsing still works" wait_for 10 title_is "$WE" "Altrum Find Fixture — altrum"
sleep 1.0
check "history disabled: the new visit is not recorded (still 1 row)" test \
    "$(sqlite_val "$P2DB" "SELECT count(*) || '|' || sum(url = '$BASE/find.html') FROM history")" = "1|0"
stop_altrum "$PE"

# ===========================================================================
# Phase 2, instances F and G: two instances share the database
# ===========================================================================
rm -f "$P2DATA/altrum/session.json" "$P2DB-wal" "$P2DB-shm"
python3 - "$P2CFG" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
text = re.sub(r"(?m)^enabled = false$", "enabled = true", text)
text = re.sub(r"(?m)^retention_days = 1$", "retention_days = 0", text)
open(path, "w", encoding="utf-8").write(text)
PY
if ! launch_at "$P2ROOT" p2f; then
    bad "p2f: instance F window maps"
    exit 1
fi
WF="$NEW_WIN"
PF="$LAUNCHED_PID"
if ! launch_at "$P2ROOT" p2g; then
    bad "p2g: instance G window maps"
    exit 1
fi
WG="$NEW_WIN"
PG="$LAUNCHED_PID"
check "shared store: both instances have windows" test -n "$WF" -a -n "$WG"
goto "$WF" "$BASE/find.html?f=1"
check "shared store: first instance browses its page" wait_for 10 title_is "$WF" "Altrum Find Fixture — altrum"
goto "$WG" "$BASE/target.html?g=1"
check "shared store: second instance browses its page" wait_for 10 title_is "$WG" "Altrum Redirect Target — altrum"
check "shared store: both instances record history into the same database" wait_for 10 sqlite_is "$P2DB" "SELECT sum(url LIKE '%find.html?f=1%') || '|' || sum(url LIKE '%target.html?g=1%') FROM history" \
        "1|1"
check "shared store: the database passes an integrity check" test "$(sqlite_val "$P2DB" 'PRAGMA integrity_check')" = "ok"
check "shared store: only the session-lock holder writes the session file" bash -c '
    grep -q "find.html?f=1" "$0" && ! grep -q "target.html?g=1" "$0"' "$P2APPDATA/session.json"
stop_altrum "$PG"
stop_altrum "$PF"

# ===========================================================================
# Phase 2, instance H: omnibox combines search, history and bookmarks locally
# (a local search engine template keeps every request on 127.0.0.1)
# ===========================================================================
P3ROOT="$TMP/p3"
P3APPDATA="$P3ROOT/data/altrum"
P3DB="$P3APPDATA/altrum.db"
mkdir -p "$P3ROOT/config/altrum" "$P3ROOT/data" "$P3ROOT/home"
cat > "$P3ROOT/config/altrum/config.toml" <<EOF
[search]
default_engine = "Local"

[[search.engines]]
name = "Local"
template = "$BASE/search?q={query}"

[history]
retention_days = 0
EOF
chmod 600 "$P3ROOT/config/altrum/config.toml"
if ! launch_at "$P3ROOT" p3; then
    bad "p3: instance H window maps"
    exit 1
fi
WH="$NEW_WIN"
PH="$LAUNCHED_PID"
check "omnibox: fresh profile starts on the new-tab page" wait_for 6 title_is "$WH" "altrum"

# Search: the first suggestion is the local search engine result.
press "$WH" ctrl+l
sleep 0.3
"$XD" type --clearmodifiers --delay 20 -- "cobalt wren"
sleep 1.0
"$XD" key --clearmodifiers Return
check "omnibox: typed search terms use the configured local engine" wait_for 10 title_is "$WH" "Altrum Search Fixture — altrum"
check "omnibox: the search is recorded like any other committed page" wait_for 8 sqlite_is "$P3DB" "SELECT count(*) FROM history WHERE url LIKE '$BASE/search?q=cobalt%' AND title = 'Altrum Search Fixture'" \
        "1"

# Populate history and one bookmark, then close the site tab so that the
# open-tabs group cannot shadow the history/bookmark suggestions.
goto "$WH" "$BASE/find.html"
check "omnibox: setup visit of find.html" wait_for 10 title_is "$WH" "Altrum Find Fixture — altrum"
sleep 0.8
goto "$WH" "$BASE/target.html"
check "omnibox: setup visit of target.html" wait_for 10 title_is "$WH" "Altrum Redirect Target — altrum"
sleep 0.8
press "$WH" ctrl+d
sleep 0.7
"$XD" type --clearmodifiers --delay 20 -- "Omni Bookmark Alpha"
sleep 0.2
press "$WH" Tab
press "$WH" Tab
"$XD" type --clearmodifiers --delay 20 -- "OmniFolder"
sleep 0.2
press "$WH" Tab
"$XD" type --clearmodifiers --delay 20 -- "omnitag"
sleep 0.2
"$XD" key --clearmodifiers Return
check "omnibox: setup bookmark saved" wait_for 8 sqlite_is "$P3DB" "SELECT count(*) FROM bookmarks WHERE title = 'Omni Bookmark Alpha' AND url = '$BASE/target.html'" \
        "1"
press "$WH" ctrl+w
sleep 0.8
if ! title_is "$WH" "altrum"; then
    press "$WH" ctrl+t
    sleep 0.8
fi
check "omnibox: closing the site tab returns to the new-tab page" wait_for 6 title_is "$WH" "altrum"

# History suggestion: [search, history] -> ArrowDown picks the history row.
press "$WH" ctrl+l
sleep 0.3
"$XD" type --clearmodifiers --delay 20 -- "find"
sleep 1.0
"$XD" key --clearmodifiers Down
sleep 0.2
"$XD" key --clearmodifiers Return
check "omnibox: ArrowDown selects the local history suggestion" wait_for 10 title_is "$WH" "Altrum Find Fixture — altrum"
press "$WH" ctrl+w
sleep 0.8
if ! title_is "$WH" "altrum"; then press "$WH" ctrl+t; sleep 0.8; fi

# Bookmark suggestion: [search, bookmark] -> ArrowDown picks the bookmark.
press "$WH" ctrl+l
sleep 0.3
"$XD" type --clearmodifiers --delay 20 -- "Omni Bookmark Alpha"
sleep 1.0
"$XD" key --clearmodifiers Down
sleep 0.2
"$XD" key --clearmodifiers Return
check "omnibox: ArrowDown selects the bookmark suggestion and opens its URL" wait_for 10 title_is "$WH" "Altrum Redirect Target — altrum"

# Direct address: the first suggestion opens exactly the URL typed.
press "$WH" ctrl+l
sleep 0.3
"$XD" type --clearmodifiers --delay 15 -- "$BASE/find.html"
sleep 0.9
"$XD" key --clearmodifiers Return
check "omnibox: a typed address opens directly from the first suggestion" wait_for 10 title_is "$WH" "Altrum Find Fixture — altrum"
press "$WH" ctrl+l
sleep 0.3
"$XD" type --clearmodifiers --delay 20 -- "do not open this"
sleep 0.4
"$XD" key --clearmodifiers Escape
sleep 0.5
check "omnibox: Escape closes without navigating" title_is "$WH" "Altrum Find Fixture — altrum"
press "$WH" ctrl+w
sleep 0.8
if ! title_is "$WH" "altrum"; then press "$WH" ctrl+t; sleep 0.8; fi
check "omnibox: ready on the new-tab page for the final check" wait_for 6 title_is "$WH" "altrum"
goto "$WH" "$BASE/redirect"
check "omnibox: redirect still commits with its target title" wait_for 10 title_is "$WH" "Altrum Redirect Target — altrum"
stop_altrum "$PH"


# ===========================================================================
# Phase 3: consent, permissions, private window, ownership, migration
# ===========================================================================
report_count() { grep -xc "$1" "$REPORT" 2>/dev/null || true; }
# report_is <line> <count>: succeeds when the report has exactly <count> lines
# equal to <line>. Use with wait_for: the count is re-read on every attempt
# (a bare "$(report_count ...)" is expanded once, before polling starts).
report_is() { [ "$(grep -xc "$1" "$REPORT" 2>/dev/null || true)" = "$2" ]; }
# click_site <win>: a real click in the middle of the site content area (the
# fixture buttons cover the whole viewport, and a real gesture is needed for
# permission requests and popups).
click_site() { focus "$1"; "$XD" click 1; sleep 0.5; }
# new_private <from-win>: press Ctrl+Shift+N in <from-win> and print the id
# of the newly mapped window titled "... altrum — private" once its chrome
# has loaded. Prints nothing when no such window appears.
new_private() {
    local from="$1" before after pw
    before="$(big_windows | tr '\n' ' ')"
    focus "$from"
    "$XD" key --clearmodifiers ctrl+shift+n
    for _ in $(seq 1 100); do
        after="$(big_windows)"
        for pw in $after; do
            case " $before " in *" $pw "*) continue ;; esac
            case "$(title_of "$pw")" in
                *"altrum — private")
                    sleep 1.8
                    focus "$pw"
                    printf '%s\n' "$pw"
                    return 0
                    ;;
            esac
        done
        sleep 0.2
    done
    return 1
}

P4ROOT="$TMP/p4"
P4CONF="$P4ROOT/config/altrum"
P4DATA="$P4ROOT/data"
P4HOME="$P4ROOT/home"
P4DL="$P4ROOT/dl"
P4APPDATA="$P4DATA/altrum"
P4DB="$P4APPDATA/altrum.db"
P4CFG="$P4CONF/config.toml"
P4SESSION="$P4APPDATA/session.json"
mkdir -p "$P4CONF" "$P4DATA" "$P4HOME" "$P4DL"
cat > "$P4CFG" <<EOF
[search]
default_engine = "Local"

[[search.engines]]
name = "Local"
template = "$BASE/search?q={query}"

[history]
retention_days = 0

[downloads]
dir = "$P4DL"
ask = false

[artwork]
mode = "matrix"
speed = 1.5

[artwork.params]
"matrix.fall" = 2.0

[consent]
usage_stats = true
crash_reports = true

[privacy]
clear_on_exit = true
gpc = true
dnt = true
EOF
chmod 600 "$P4CFG"

# --- instance p4a: consent, artwork, permissions, private window, exit -----
if ! launch_at "$P4ROOT" p4a; then
    bad "p4a: window maps"
    exit 1
fi
WP="$NEW_WIN"
PP="$LAUNCHED_PID"
check "p3: first launch shows the new-tab page" wait_for 6 title_is "$WP" "altrum"
check "store: a fresh database is schema version 2 with the new tables" wait_for 10 sqlite_is "$P4DB" \
    "SELECT (SELECT user_version FROM pragma_user_version) || '|' || (SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('bookmarks','downloads','history','instances','meta','permissions'))" \
    "2|6"
check "store: downloads table has the owner column" test \
    "$(sqlite_val "$P4DB" "SELECT count(*) FROM pragma_table_info('downloads') WHERE name = 'owner'")" = "1"
check "config: loading the file does not rewrite it (custom artwork and consent still on disk)" bash -c 'grep -qx "speed = 1.5" "$0" && grep -qx "usage_stats = true" "$0" && grep -qx "\"matrix.fall\" = 2.0" "$0"' "$P4CFG"
check "instances: the running instance registers itself" wait_for 8 sqlite_is "$P4DB" "SELECT count(*) || '|' || max(pid = $PP) FROM instances" "1|1"

# Consent: every category switches off in one step from the palette (the
# same command the privacy dashboard's prominent button sends).
palette_run "$WP" "disable all optional data sharing"
check "consent: disable-all writes every category as false" wait_for 8 bash -c '
    f="$0"
    grep -qx "usage_stats = false" "$f" && grep -qx "performance_diagnostics = false" "$f" &&
    grep -qx "crash_reports = false" "$f" && grep -qx "error_reports = false" "$f" &&
    grep -qx "feature_usage = false" "$f" && grep -qx "remote_suggestions = false" "$f"' "$P4CFG"
check "consent: no category is left enabled in config.toml" bash -c '! grep -qE "^(usage_stats|performance_diagnostics|crash_reports|error_reports|feature_usage|remote_suggestions) = true$" "$0"' "$P4CFG"
check "consent: unrelated privacy settings survive the rewrite" bash -c 'grep -qx "clear_on_exit = true" "$0" && grep -qx "gpc = true" "$0" && grep -qx "dnt = true" "$0" && grep -qx "mode = \"matrix\"" "$0"' "$P4CFG"

# Artwork: a random mode from the palette changes the mode only; custom speed
# and mode parameters survive the config rewrite.
palette_run "$WP" "artwork: random mode"
check "artwork: random mode saves a different, animated mode" wait_for 8 bash -c '
    f="$0"
    ! grep -qx "mode = \"matrix\"" "$f" && ! grep -qx "mode = \"static\"" "$f" && grep -qE "^mode = \"[a-z]+\"$" "$f"' "$P4CFG"
SAVED_MODE="$(sed -n 's/^mode = "\(.*\)"$/\1/p' "$P4CFG" | head -1)"
check "artwork: the saved mode has a non-empty name" test -n "$SAVED_MODE"
check "artwork: custom speed survives the rewrite" bash -c 'grep -qx "speed = 1.5" "$0"' "$P4CFG"
check "artwork: mode-specific parameter survives the rewrite" bash -c 'grep -qx "\"matrix.fall\" = 2.0" "$0"' "$P4CFG"

# Permissions: /perm-notify.html asks for notifications from a full-viewport
# button. The overlay focuses [deny] when it opens; Tab moves to [always
# deny], Shift+Tab to [always allow].
goto "$WP" "$BASE/perm-notify.html"
check "permissions: notification fixture loads" wait_for 10 title_is "$WP" "Altrum Notify Fixture — altrum"
click_site "$WP"
sleep 1.0
"$XD" key --clearmodifiers Escape
check "permissions: Escape denies a fresh request (default deny)" wait_for 8 report_is 'notify=denied' 1
check "permissions: a one-off denial stores no decision" test "$(sqlite_val "$P4DB" 'SELECT count(*) FROM permissions')" = "0"

goto "$WP" "$BASE/perm-notify.html?flow=allow"
check "permissions: fixture reloads for the always-allow flow" wait_for 10 title_is "$WP" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WP"
sleep 1.0
"$XD" key --clearmodifiers shift+Tab
sleep 0.25
"$XD" key --clearmodifiers Return
check "permissions: Shift+Tab reaches [always allow] and the page is granted" wait_for 8 report_is 'notify=granted' 1
check "permissions: always-allow is stored for the exact origin and kind" wait_for 8 sqlite_is "$P4DB" \
    "SELECT origin || '|' || kind || '|' || decision FROM permissions" "$BASE|notifications|allow"

goto "$WP" "$BASE/perm-notify.html?flow=auto-allow"
sleep 0.3
click_site "$WP"
sleep 0.6
check "permissions: a stored allow grants the next request without a prompt" wait_for 8 report_is 'notify=granted' 2

# The same permission on another origin (localhost vs 127.0.0.1) is a
# separate decision.
goto "$WP" "http://localhost:$HTTP_PORT/perm-notify.html"
check "permissions: second-origin fixture loads on localhost" wait_for 10 title_is "$WP" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WP"
sleep 1.0
"$XD" key --clearmodifiers Tab
sleep 0.25
"$XD" key --clearmodifiers Return
check "permissions: Tab reaches [always deny] and the page is denied" wait_for 8 report_is 'notify=denied' 2
check "permissions: always-deny is stored for the localhost origin" wait_for 8 sqlite_is "$P4DB" \
    "SELECT origin || '|' || decision FROM permissions WHERE origin LIKE 'http://localhost:%'" "http://localhost:$HTTP_PORT|deny"
check "permissions: the 127.0.0.1 allow is untouched by the localhost decision" test \
    "$(sqlite_val "$P4DB" "SELECT origin || '|' || decision FROM permissions WHERE origin = '$BASE'")" = "$BASE|allow"

goto "$WP" "http://localhost:$HTTP_PORT/perm-notify.html?flow=auto-deny"
sleep 0.3
click_site "$WP"
sleep 0.6
check "permissions: a stored deny denies the next request without a prompt" wait_for 8 report_is 'notify=denied' 3

# --- private window: Ctrl+Shift+N spawns a separate ephemeral process ------
D0="$(sqlite_val "$P4DB" 'SELECT count(*) FROM downloads')"
PW="$(new_private "$WP")"
if [ -z "$PW" ]; then
    bad "private: Ctrl+Shift+N opens a private window"
else
    ok "private: Ctrl+Shift+N opens a second window"
    PWPID="$("$XD" getwindowpid "$PW" 2>/dev/null || true)"
    [ -n "$PWPID" ] && PIDS+=("$PWPID")
    check "private: the private window is titled as such" wait_for 6 title_is "$PW" "altrum — private"
    check "private: it runs in its own process, not the normal one" test -n "$PWPID" -a "$PWPID" != "$PP"
    focus "$PW"
    check "private: the private process does not register as a persistent instance" wait_for 6 sqlite_is "$P4DB" "SELECT count(*) || '|' || max(pid = $PP) FROM instances" "1|1"

    goto "$PW" "$BASE/target.html?private=1"
    check "private: site pages load in the private window" wait_for 10 title_is "$PW" "Altrum Redirect Target — altrum — private"
    sleep 0.6
    goto "$PW" "$BASE/cookie.html?tag=pc1"
    check "private: a cookie set in the private window is new (pc1=set)" wait_for 8 report_grep "cookie-pc1=set"
    goto "$PW" "$BASE/cookie.html?tag=pc2"
    check "private: the same private window keeps its own cookie (pc2=had)" wait_for 8 report_grep "cookie-pc2=had"

    # Normal window: its own page still gets a history row and the session
    # file records the normal tab; nothing from the private window may appear.
    goto "$WP" "$BASE/find.html?normal=1"
    check "normal window: browsing still works while a private window is open" wait_for 10 title_is "$WP" "Altrum Find Fixture — altrum"
    check "normal window: the visit is recorded in history" wait_for 8 sqlite_is "$P4DB" "SELECT count(*) FROM history WHERE url = '$BASE/find.html?normal=1'" "1"
    check "session: the normal window saves its own tab" wait_for 8 grep -q 'find.html?normal=1' "$P4SESSION"

    # Private omnibox: the query matches normal history, but a private window
    # shows only the local search suggestion, so ArrowDown + Enter searches
    # instead of reopening the earlier page.
    press "$PW" ctrl+l
    sleep 0.3
    "$XD" type --clearmodifiers --delay 20 -- "perm-notify"
    sleep 1.0
    "$XD" key --clearmodifiers Down
    sleep 0.25
    "$XD" key --clearmodifiers Return
    check "private: omnibox does not suggest normal history (the query is searched)" wait_for 10 title_is "$PW" "Altrum Search Fixture — altrum — private"

    # Private download: saved to disk like a normal one, never in the DB.
    goto "$PW" "$BASE/download/report?n=priv"
    check "private: download completes on disk like a normal one" wait_for 12 bash -c '[ "$(stat -c "%s" "$0" 2>/dev/null)" = "4096" ]' "$P4DL/report final.txt"
    check "private: the download is not written to the persistent download table" test "$(sqlite_val "$P4DB" 'SELECT count(*) FROM downloads')" = "$D0"
    sleep 0.5
    palette_run "$PW" "close window"
    check "private: closing the private window ends its process" wait_for 8 bash -c '! kill -0 "$0" 2>/dev/null' "$PWPID"

    # A second private window starts from a clean ephemeral context.
    PW2="$(new_private "$WP")"
    if [ -z "$PW2" ]; then
        bad "private: a second private window opens"
    else
        ok "private: a second private window opens"
        PWPID2="$("$XD" getwindowpid "$PW2" 2>/dev/null || true)"
        [ -n "$PWPID2" ] && PIDS+=("$PWPID2")
        goto "$PW2" "$BASE/cookie.html?tag=pc3"
        check "private: a new private window cannot see the closed window's cookie (pc3=set)" wait_for 8 report_grep "cookie-pc3=set"
        palette_run "$PW2" "close window"
        check "private: the second private window also exits on close" wait_for 8 bash -c '! kill -0 "$0" 2>/dev/null' "$PWPID2"
    fi

    # Nothing from the private window reached persistent storage.
    check "private: private URLs never enter the history table" test \
        "$(sqlite_val "$P4DB" "SELECT count(*) FROM history WHERE url LIKE '%private=1%' OR url LIKE '%tag=pc%' OR url LIKE '%q=perm-notify%'")" = "0"
    check "private: no private download reached the download table" test \
        "$(sqlite_val "$P4DB" "SELECT count(*) FROM downloads WHERE url LIKE '%n=priv%'")" = "0"
    check "private: session.json holds no private URL" bash -c '! grep -qE "private=1|tag=pc|q=perm-notify" "$0"' "$P4SESSION"

    # clear_on_exit: cookies set in the normal window live until it closes.
    goto "$WP" "$BASE/cookie.html?tag=ce1"
    check "clear-on-exit: the normal window sets its own cookie (ce1=set)" wait_for 8 report_grep "cookie-ce1=set"
    goto "$WP" "$BASE/cookie.html?tag=ce2"
    check "clear-on-exit: the cookie persists during the session (ce2=had)" wait_for 8 report_grep "cookie-ce2=had"
fi
# Turning an active site tab into an internal page would leave the site tab
# in place (internal pages open as extra tabs), and the next launch restores
# every site tab. Close the site tab explicitly so the saved session holds
# no site page.
press "$WP" ctrl+t
sleep 0.8
press "$WP" ctrl+shift+Tab
sleep 0.6
press "$WP" ctrl+w
sleep 0.8
if ! title_is "$WP" "altrum"; then
    press "$WP" ctrl+t
    sleep 0.8
fi
check "p4a: back on the new-tab page (the session keeps no site tab)" wait_for 6 title_is "$WP" "altrum"
palette_run "$WP" "close window"
check "p4a: closing the window via the palette ends the process" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PP"
check "p4a: a clean exit unregisters the instance" wait_for 6 sqlite_is "$P4DB" 'SELECT count(*) FROM instances' "0"
check "p4a: the saved session holds no site page" bash -c '! grep -q "cookie.html" "$0" && ! grep -q "perm-notify" "$0"' "$P4SESSION"

# --- instance p4b: persisted decisions, global block, clear-on-exit, downloads
python3 - "$P4CFG" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
text = re.sub(r"(?m)^block_notifications = false$", "block_notifications = true", text)
open(path, "w", encoding="utf-8").write(text)
PY
check "p4b: config now blocks notifications globally" bash -c 'grep -qx "block_notifications = true" "$0"' "$P4CFG"
if ! launch_at "$P4ROOT" p4b; then
    bad "p4b: window maps"
    exit 1
fi
WP2="$NEW_WIN"
PB2="$LAUNCHED_PID"
check "p4b: relaunch starts on the new-tab page" wait_for 6 title_is "$WP2" "altrum"
check "permissions: stored decisions survive a restart" wait_for 8 sqlite_is "$P4DB" \
    "SELECT group_concat(origin || '|' || kind || '|' || decision, ',') FROM (SELECT * FROM permissions ORDER BY origin, kind)" \
    "$BASE|notifications|allow,http://localhost:$HTTP_PORT|notifications|deny"

# A global category block denies without asking, even where the origin was
# stored as always-allow.
goto "$WP2" "$BASE/perm-notify.html"
check "permissions: notify fixture loads after relaunch" wait_for 10 title_is "$WP2" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WP2"
sleep 0.8
check "permissions: global block overrides a stored allow (denied, no prompt)" wait_for 8 report_is 'notify=denied' 4

# clear_on_exit cleared the cookie when p4a closed.
goto "$WP2" "$BASE/cookie.html?tag=ce3"
check "clear-on-exit: after relaunch the old cookie is gone (ce3=set)" wait_for 10 report_grep "cookie-ce3=set"
goto "$WP2" "$BASE/cookie.html?tag=ce4"
check "clear-on-exit: the fresh cookie persists normally (ce4=had)" wait_for 8 report_grep "cookie-ce4=had"

# Artwork and privacy preferences loaded from disk survive another rewrite.
palette_run "$WP2" "theme: amber"
check "config: palette theme change persists again" wait_for 8 bash -c 'grep -qx "name = \"amber\"" "$0"' "$P4CFG"
check "artwork: the random mode survives a restart and config rewrite" bash -c 'grep -qx "mode = \"$1\"" "$0"' "$P4CFG" "$SAVED_MODE"
check "artwork: speed and parameter survive a restart and config rewrite" bash -c 'grep -qx "speed = 1.5" "$0" && grep -qx "\"matrix.fall\" = 2.0" "$0"' "$P4CFG"
check "consent: every category is still off after the rewrite" bash -c '! grep -qE "^(usage_stats|performance_diagnostics|crash_reports|error_reports|feature_usage|remote_suggestions) = true$" "$0"' "$P4CFG"
check "config: privacy and permission switches reload correctly" bash -c 'grep -qx "clear_on_exit = true" "$0" && grep -qx "block_notifications = true" "$0" && grep -qx "gpc = true" "$0"' "$P4CFG"

# --- concurrent downloads: ownership, same URL twice, orphan recovery -------
goto "$WP2" "$BASE/download/medium?n=owner1"
check "downloads: the first instance starts a long download owned by its process" wait_for 10 sqlite_is "$P4DB" \
    "SELECT state || '|' || (owner LIKE '$PB2-%') FROM downloads WHERE url LIKE '%n=owner1%'" "downloading|1"
if ! launch_at "$P4ROOT" p4c; then
    bad "p4c: second instance window maps"
    exit 1
fi
WP3="$NEW_WIN"
PC3="$LAUNCHED_PID"
check "instances: both running instances are registered" wait_for 8 sqlite_is "$P4DB" 'SELECT count(*) FROM instances' "2"
sleep 1.0
check "downloads: a second instance starting does not interrupt the first instance's active download" test \
    "$(sqlite_val "$P4DB" "SELECT state FROM downloads WHERE url LIKE '%n=owner1%'")" = "downloading"
check "instances: the second instance is visible as a distinct owner" test \
    "$(sqlite_val "$P4DB" "SELECT count(*) FROM instances WHERE pid = $PC3")" = "1"

# Both instances fetch the very same URL at about the same time: each row is
# owned by the instance that started it.
goto "$WP3" "$BASE/download/medium?n=same"
sleep 0.9
goto "$WP2" "$BASE/download/medium?n=same"
check "downloads: the same URL downloaded by two instances creates two owned rows" wait_for 12 sqlite_is "$P4DB" \
    "SELECT count(*) || '|' || count(DISTINCT owner) || '|' || sum(state = 'downloading') FROM downloads WHERE url LIKE '%n=same%'" "2|2|2"
check "downloads: each row is owned by the instance that started it" wait_for 4 sqlite_is "$P4DB" \
    "SELECT group_concat(CASE WHEN owner LIKE '$PB2-%' THEN 'first' WHEN owner LIKE '$PC3-%' THEN 'second' END, ',') FROM (SELECT owner FROM downloads WHERE url LIKE '%n=same%' ORDER BY owner)" \
    "first,second"
check "downloads: all three concurrent downloads complete" wait_for 30 sqlite_is "$P4DB" \
    "SELECT count(*) || '|' || sum(state != 'completed') FROM downloads WHERE url LIKE '%download/medium%'" "3|0"
check "downloads: the three completed rows have distinct owners and destinations" test \
    "$(sqlite_val "$P4DB" "SELECT count(*) || '|' || count(DISTINCT owner) || '|' || count(DISTINCT path) FROM downloads WHERE url LIKE '%download/medium%' AND state = 'completed'")" = "3|2|3"
check "downloads: three separate files were written (no collision overwrite)" test \
    "$(ls -1 "$P4DL" | grep -c '^medium')" = "3"
palette_run "$WP3" "close window"
check "instances: the second instance exits cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PC3"
check "downloads: the completed rows are unchanged after the second instance exits" test \
    "$(sqlite_val "$P4DB" "SELECT count(*) || '|' || sum(state = 'completed') FROM downloads WHERE url LIKE '%download/medium%'")" = "3|3"
check "instances: only the first instance remains registered" wait_for 8 sqlite_is "$P4DB" "SELECT count(*) || '|' || max(pid = $PB2) FROM instances" "1|1"

# Orphan recovery: kill the owner hard while a download is active, then start
# a fresh instance. Its startup sweep marks the orphan interrupted but leaves
# finished rows alone.
goto "$WP2" "$BASE/download/medium?n=orphan"
check "downloads: an active download owned by the second instance is running" wait_for 10 sqlite_is "$P4DB" \
    "SELECT state || '|' || (owner LIKE '$PB2-%') FROM downloads WHERE url LIKE '%n=orphan%'" "downloading|1"
kill -KILL "$PB2" 2>/dev/null
wait_for 6 bash -c '! kill -0 "$0" 2>/dev/null' "$PB2"
sleep 0.5
if ! launch_at "$P4ROOT" p4d; then
    bad "p4d: relaunch after a crash maps a window"
    exit 1
fi
WP4="$NEW_WIN"
PD4="$LAUNCHED_PID"
check "recovery: the crashed instance's orphaned download is marked interrupted" wait_for 12 sqlite_is "$P4DB" \
    "SELECT state || '|' || reason FROM downloads WHERE url LIKE '%n=orphan%'" "interrupted|browser closed before the download finished"
check "recovery: the dead instance row is cleaned up and the new one registered" wait_for 8 sqlite_is "$P4DB" \
    "SELECT count(*) || '|' || max(pid = $PD4) FROM instances" "1|1"
check "recovery: finished downloads are untouched by the orphan sweep" test \
    "$(sqlite_val "$P4DB" "SELECT count(*) || '|' || sum(state = 'completed') FROM downloads WHERE url LIKE '%download/medium%'")" = "4|3"
stop_altrum "$PD4"

# --- migration: a schema v1 database is upgraded in place ------------------
P5ROOT="$TMP/p5"
P5APPDATA="$P5ROOT/data/altrum"
P5DB="$P5APPDATA/altrum.db"
P5CFG="$P5ROOT/config/altrum/config.toml"
mkdir -p "$P5ROOT/config/altrum" "$P5ROOT/data" "$P5ROOT/home"
python3 - "$P5DB" <<'PY'
import os, sqlite3, sys, time
os.makedirs(os.path.dirname(sys.argv[1]), exist_ok=True)
con = sqlite3.connect(sys.argv[1])
con.executescript("""
PRAGMA user_version = 1;
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    url         TEXT NOT NULL,
    title       TEXT NOT NULL DEFAULT '',
    visit_count INTEGER NOT NULL DEFAULT 1,
    first_visit INTEGER NOT NULL,
    last_visit  INTEGER NOT NULL,
    scope       TEXT NOT NULL DEFAULT 'normal',
    UNIQUE (url, scope)
);
CREATE INDEX history_scope_last_visit ON history (scope, last_visit DESC);
CREATE TABLE bookmarks (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    url     TEXT NOT NULL UNIQUE,
    title   TEXT NOT NULL,
    folder  TEXT NOT NULL DEFAULT '',
    tags    TEXT NOT NULL DEFAULT '',
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL
);
CREATE INDEX bookmarks_folder ON bookmarks (folder, title);
CREATE TABLE downloads (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    url            TEXT NOT NULL,
    origin         TEXT NOT NULL DEFAULT '',
    filename       TEXT NOT NULL,
    path           TEXT NOT NULL DEFAULT '',
    state          TEXT NOT NULL,
    reason         TEXT NOT NULL DEFAULT '',
    bytes_total    INTEGER NOT NULL DEFAULT 0,
    bytes_received INTEGER NOT NULL DEFAULT 0,
    started_at     INTEGER NOT NULL,
    finished_at    INTEGER,
    scope          TEXT NOT NULL DEFAULT 'normal'
);
CREATE INDEX downloads_started ON downloads (started_at DESC, id DESC);
""")
now = int(time.time())
con.execute("INSERT INTO meta (key, value) VALUES ('schema_version', '1')")
con.execute("INSERT INTO history (url, title, visit_count, first_visit, last_visit, scope) VALUES ('https://old.example/page', 'Old Page', 3, ?, ?, 'normal')", (now - 600, now - 60))
con.execute("INSERT INTO bookmarks (url, title, folder, tags, created, updated) VALUES ('https://old.example/page', 'Old Bookmark', 'Reading', 'keep', 1, 1)")
con.execute("INSERT INTO downloads (url, origin, filename, path, state, reason, bytes_total, bytes_received, started_at, finished_at, scope) VALUES ('https://old.example/a.bin', 'https://old.example', 'a.bin', '/tmp/a.bin', 'completed', '', 10, 10, 5, 6, 'normal')")
con.execute("INSERT INTO downloads (url, origin, filename, state, bytes_total, bytes_received, started_at, scope) VALUES ('https://old.example/b.bin', 'https://old.example', 'b.bin', 'downloading', 1000, 10, 7, 'normal')")
con.commit()
con.close()
PY
if ! launch_at "$P5ROOT" p5; then
    bad "p5: window maps on the migrated profile"
    exit 1
fi
W5="$NEW_WIN"
P5="$LAUNCHED_PID"
check "migration: a schema v1 database is upgraded to user_version 2 on launch" wait_for 12 sqlite_is "$P5DB" 'PRAGMA user_version' "2"
check "migration: the new tables exist and meta records the schema version" test \
    "$(sqlite_val "$P5DB" "SELECT (SELECT group_concat(name, ',') FROM (SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name)) || '|' || (SELECT value FROM meta WHERE key = 'schema_version')")" = \
    "bookmarks,downloads,history,instances,meta,permissions|2"
check "migration: the history row is preserved" test \
    "$(sqlite_val "$P5DB" "SELECT title || '|' || visit_count || '|' || scope FROM history WHERE url = 'https://old.example/page'")" = "Old Page|3|normal"
check "migration: the bookmark is preserved" test \
    "$(sqlite_val "$P5DB" "SELECT title || '|' || folder || '|' || tags FROM bookmarks WHERE url = 'https://old.example/page'")" = "Old Bookmark|Reading|keep"
check "migration: the finished download is preserved with an empty owner" test \
    "$(sqlite_val "$P5DB" "SELECT filename || '|' || state || '|' || bytes_received || '|' || path || '|' || owner FROM downloads WHERE url = 'https://old.example/a.bin'")" = "a.bin|completed|10|/tmp/a.bin|"
check "migration: the old in-flight row (no owner) is swept as interrupted" wait_for 8 sqlite_is "$P5DB" \
    "SELECT state || '|' || reason FROM downloads WHERE url = 'https://old.example/b.bin'" "interrupted|browser closed before the download finished"
check "migration: the migrated database passes an integrity check" test "$(sqlite_val "$P5DB" 'PRAGMA integrity_check')" = "ok"

# A fresh profile has every optional data-sharing category off: the first
# settings write spells the defaults out.
palette_run "$W5" "theme: mono"
check "defaults: first palette write stores the config" wait_for 8 bash -c 'grep -qx "name = \"mono\"" "$0"' "$P5CFG"
check "defaults: every optional data-sharing category defaults to off" bash -c '
    f="$0"
    grep -qx "usage_stats = false" "$f" && grep -qx "performance_diagnostics = false" "$f" &&
    grep -qx "crash_reports = false" "$f" && grep -qx "error_reports = false" "$f" &&
    grep -qx "feature_usage = false" "$f" && grep -qx "remote_suggestions = false" "$f"' "$P5CFG"
check "defaults: the privacy section is the Standard preset (third-party cookies blocked, GPC and HTTPS-first on, DNT and clear-on-exit off, no global permission blocks)" bash -c '
    [ "$1" = "preset=\"standard\"
cookie_policy=\"block_third_party\"
itp=true
clear_on_exit=false
gpc=true
dnt=false
webrtc=true
https_first=true" ] &&
    grep -qx "block_notifications = false" "$0" && grep -qx "block_camera = false" "$0"' "$P5CFG" "$(privacy_section "$P5CFG")"
# The palette applies the named presets through the same validated, atomic
# save path as the settings page: every field of the preset is written.
palette_run "$W5" "privacy: strict preset"
check "presets: palette applies the strict privacy preset" wait_for 8 bash -c '
    [ "$1" = "preset=\"strict\"
cookie_policy=\"block_third_party\"
itp=true
clear_on_exit=true
gpc=true
dnt=true
webrtc=false
https_first=true" ]' _ "$(privacy_section "$P5CFG")"
check "presets: a preset leaves content blocking and permissions alone" bash -c 'grep -qx "block_social = false" "$0" && grep -qx "block_notifications = false" "$0"' "$P5CFG"
palette_run "$W5" "privacy: maximum preset"
check "presets: palette applies the maximum privacy preset (all website cookies rejected)" wait_for 8 bash -c '
    [ "$1" = "preset=\"maximum\"
cookie_policy=\"block_all\"
itp=true
clear_on_exit=true
gpc=true
dnt=true
webrtc=false
https_first=true" ]' _ "$(privacy_section "$P5CFG")"
palette_run "$W5" "privacy: standard preset"
check "presets: palette switches back to the standard preset" wait_for 8 bash -c '
    [ "$1" = "preset=\"standard\"
cookie_policy=\"block_third_party\"
itp=true
clear_on_exit=false
gpc=true
dnt=false
webrtc=true
https_first=true" ]' _ "$(privacy_section "$P5CFG")"
check "defaults: content blocking starts on the standard preset" bash -c '
    f="$0"
    grep -qx "enabled = true" "$f" && grep -qx "preset = \"standard\"" "$f" && grep -qx "block_social = false" "$f" &&
    grep -qx "exceptions = \[\]" "$f"' "$P5CFG"
stop_altrum "$P5"

# ===========================================================================
# Phase 5.1: privacy config compatibility, preset consistency, and
# multi-instance clear-on-exit
# ===========================================================================
check "p51: the saved config no longer carries the two removed engine switches" bash -c '! grep -q "dns_prefetch" "$0" && ! grep -q "hyperlink_auditing" "$0"' "$P5CFG"

# (a) An old config that still lists dns_prefetch / hyperlink_auditing: the
# keys are accepted and ignored, the file is not rewritten on load (no
# warning badge is raised for them), and the next real save drops them.
O1ROOT="$TMP/o1"
O1CFG="$O1ROOT/config/altrum/config.toml"
mkdir -p "$O1ROOT/config/altrum" "$O1ROOT/data" "$O1ROOT/home"
cat > "$O1CFG" <<'TOML'
[privacy]
dns_prefetch = true
hyperlink_auditing = true
TOML
chmod 600 "$O1CFG"
O1SUM="$(sha256sum "$O1CFG" | cut -d' ' -f1)"
if ! launch_at "$O1ROOT" o1; then
    bad "p51: window maps with deprecated engine switches on disk"
    exit 1
fi
WO1="$NEW_WIN"
PO1="$LAUNCHED_PID"
sleep 1.2
check "p51: deprecated engine switches are loaded without rewriting the config file" test "$(sha256sum "$O1CFG" | cut -d' ' -f1)" = "$O1SUM"
palette_run "$WO1" "theme: amber"
check "p51: the next save drops the deprecated engine switches" wait_for 8 bash -c '
    grep -qx "name = \"amber\"" "$0" && ! grep -q "dns_prefetch" "$0" && ! grep -q "hyperlink_auditing" "$0"' "$O1CFG"
check "p51: a config with only deprecated keys is the standard privacy preset (no engine switch is claimed)" bash -c '
    [ "$1" = "preset=\"standard\"
cookie_policy=\"block_third_party\"
itp=true
clear_on_exit=false
gpc=true
dnt=false
webrtc=true
https_first=true" ]' _ "$(privacy_section "$O1CFG")"
palette_run "$WO1" "close window"
check "p51: the deprecated-keys instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PO1"

# (b) A named preset with one contradicting value: the file stays untouched
# on load, the effective values are kept, and the next save labels the preset
# custom instead of pretending the file still matches strict.
O2ROOT="$TMP/o2"
O2CFG="$O2ROOT/config/altrum/config.toml"
mkdir -p "$O2ROOT/config/altrum" "$O2ROOT/data" "$O2ROOT/home"
cat > "$O2CFG" <<'TOML'
[privacy]
preset = "strict"
cookie_policy = "block_third_party"
itp = true
clear_on_exit = true
gpc = true
dnt = false
webrtc = false
https_first = true
TOML
chmod 600 "$O2CFG"
O2SUM="$(sha256sum "$O2CFG" | cut -d' ' -f1)"
if ! launch_at "$O2ROOT" o2; then
    bad "p51: window maps with a mismatching preset config"
    exit 1
fi
WO2="$NEW_WIN"
PO2="$LAUNCHED_PID"
sleep 1.2
check "p51: a preset that contradicts its values is not rewritten on load" test "$(sha256sum "$O2CFG" | cut -d' ' -f1)" = "$O2SUM"
palette_run "$WO2" "theme: amber"
check "p51: the next save preserves every explicit value" wait_for 8 bash -c '
    [ "$1" = "preset=\"custom\"
cookie_policy=\"block_third_party\"
itp=true
clear_on_exit=true
gpc=true
dnt=false
webrtc=false
https_first=true" ] && grep -qx "name = \"amber\"" "$0"' "$O2CFG" "$(privacy_section "$O2CFG")"
palette_run "$WO2" "close window"
check "p51: the mismatching-preset instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PO2"

# (c) A partial config naming only "strict": the missing values come from the
# defaults, which do not match strict, so the effective preset is custom and
# the explicit values (none beyond the name) are kept. Nothing is rewritten
# on load; the saved file spells the effective values out under custom.
O3ROOT="$TMP/o3"
O3CFG="$O3ROOT/config/altrum/config.toml"
mkdir -p "$O3ROOT/config/altrum" "$O3ROOT/data" "$O3ROOT/home"
printf '[privacy]\npreset = "strict"\n' > "$O3CFG"
chmod 600 "$O3CFG"
O3SUM="$(sha256sum "$O3CFG" | cut -d' ' -f1)"
if ! launch_at "$O3ROOT" o3; then
    bad "p51: window maps with a partial named preset config"
    exit 1
fi
WO3="$NEW_WIN"
PO3="$LAUNCHED_PID"
sleep 1.2
check "p51: a partial preset config is left untouched on load" test "$(sha256sum "$O3CFG" | cut -d' ' -f1)" = "$O3SUM"
palette_run "$WO3" "theme: amber"
check "p51: a partial named preset that does not match the defaults is saved as custom with the standard values" wait_for 8 bash -c '
    [ "$1" = "preset=\"custom\"
cookie_policy=\"block_third_party\"
itp=true
clear_on_exit=false
gpc=true
dnt=false
webrtc=true
https_first=true" ]' _ "$(privacy_section "$O3CFG")"
palette_run "$WO3" "close window"
check "p51: the partial-config instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PO3"

# --- clear-on-exit across instances on one profile ---------------------------
# Two normal windows share a profile whose clear_on_exit is on. Each Altrum
# process has its own WebKit network process and cookie jar, and the jar is
# written to data/altrum/webkit/sites/cookies (a Netscape-style text file).
# Closing the first window must NOT clear data the second is still using;
# only the last normal window clears, then removes the pending marker. A
# fresh launch must find the cookie gone. Session restore is off in these
# profiles so the relaunch does not reopen a saved site tab that would set a
# cookie again before the check.
MIROOT="$TMP/mi"
MICFG="$MIROOT/config/altrum/config.toml"
MIPEND="$MIROOT/data/altrum/clear-on-exit.pending"
MICCOOKIES="$MIROOT/data/altrum/webkit/sites/cookies"
mkdir -p "$MIROOT/config/altrum" "$MIROOT/data" "$MIROOT/home"
cat > "$MICFG" <<'TOML'
[behavior]
restore_session = false

[privacy]
preset = "custom"
cookie_policy = "block_third_party"
itp = true
clear_on_exit = true
gpc = true
dnt = false
webrtc = true
https_first = true
TOML
chmod 600 "$MICFG"
if ! launch_at "$MIROOT" mi1; then
    bad "p51: first clear-on-exit instance maps"
    exit 1
fi
WMI1="$NEW_WIN"
PMI1="$LAUNCHED_PID"
if ! launch_at "$MIROOT" mi2; then
    bad "p51: second clear-on-exit instance maps"
    exit 1
fi
WMI2="$NEW_WIN"
PMI2="$LAUNCHED_PID"
check "p51: both instances run the custom config with clear-on-exit on" bash -c 'grep -qx "clear_on_exit = true" "$0" && grep -qx "preset = \"custom\"" "$0"' "$MICFG"
goto "$WMI1" "$BASE/cookie.html?tag=mi1"
check "p51: the first instance sets the test cookie (mi1=set)" wait_for 10 report_grep "cookie-mi1=set"
check "p51: the cookie reached the profile's on-disk cookie store" wait_for 10 grep -q altrum_e2e "$MICCOOKIES"
goto "$WMI2" "$BASE/cookie.html?tag=mi2"
goto "$WMI2" "$BASE/cookie.html?tag=mi2b"
check "p51: the second normal instance keeps its own cookie while it runs (mi2b=had)" wait_for 10 report_grep "cookie-mi2b=had"
palette_run "$WMI1" "close window"
check "p51: the first window closes normally while another normal window is open" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PMI1"
check "p51: the closing non-last window left a pending clear-on-exit marker" wait_for 6 test -f "$MIPEND"
sleep 1.5
check "p51: closing the first window left the on-disk cookie store for the window still using it" grep -q altrum_e2e "$MICCOOKIES"
goto "$WMI2" "$BASE/cookie.html?tag=mi3"
check "p51: the second window still has its cookie after the first closed (mi3=had)" wait_for 10 report_grep "cookie-mi3=had"
check "p51: the on-disk cookie store is still present while the last window runs" grep -q altrum_e2e "$MICCOOKIES"
palette_run "$WMI2" "close window"
check "p51: the last normal window clears and only then exits" wait_for 15 bash -c '! kill -0 "$0" 2>/dev/null' "$PMI2"
check "p51: the pending marker is removed after the successful clear" wait_for 6 bash -c '! [ -e "$0" ]' "$MIPEND"
check "p51: the last window's clear removed the cookie from the on-disk store" wait_for 6 bash -c '! grep -q altrum_e2e "$0" 2>/dev/null' "$MICCOOKIES"
if ! launch_at "$MIROOT" mi3; then
    bad "p51: relaunch after the last window closed maps"
    exit 1
fi
WMI3="$NEW_WIN"
PMI3="$LAUNCHED_PID"
check "p51: a relaunch with session restore off starts on the new-tab page" wait_for 6 title_is "$WMI3" "altrum"
goto "$WMI3" "$BASE/cookie.html?tag=mi4"
check "p51: after the last window closed the old cookie is gone (mi4=set)" wait_for 10 report_grep "cookie-mi4=set"
palette_run "$WMI3" "close window"
check "p51: the follow-up instance clears on exit and closes" wait_for 15 bash -c '! kill -0 "$0" 2>/dev/null' "$PMI3"
check "p51: no pending marker is left behind" wait_for 6 bash -c '! [ -e "$0" ]' "$MIPEND"
check "p51: the follow-up clear removed the cookie from the on-disk store" wait_for 6 bash -c '! grep -q altrum_e2e "$0" 2>/dev/null' "$MICCOOKIES"

# --- the pending request is honoured even when the window that closes last
# has clear-on-exit off (it was started after the first window), and a close
# that cannot record its request stays open instead of exiting silently ------
MI2ROOT="$TMP/mi2"
MI2CFG="$MI2ROOT/config/altrum/config.toml"
MI2PEND="$MI2ROOT/data/altrum/clear-on-exit.pending"
MI2COOKIES="$MI2ROOT/data/altrum/webkit/sites/cookies"
mkdir -p "$MI2ROOT/config/altrum" "$MI2ROOT/data" "$MI2ROOT/home"
cat > "$MI2CFG" <<'TOML'
[behavior]
restore_session = false

[privacy]
preset = "custom"
cookie_policy = "block_third_party"
itp = true
clear_on_exit = true
gpc = true
dnt = false
webrtc = true
https_first = true
TOML
chmod 600 "$MI2CFG"
if ! launch_at "$MI2ROOT" ma; then
    bad "p51: first mixed-config instance maps"
    exit 1
fi
WMA="$NEW_WIN"
PMA="$LAUNCHED_PID"
# The first instance already read clear_on_exit = true; the second instance
# starts from the edited file with clear_on_exit = false.
sed -i 's/^clear_on_exit = true$/clear_on_exit = false/' "$MI2CFG"
check "p51: clear-on-exit was turned off on disk while the first instance runs" grep -qx "clear_on_exit = false" "$MI2CFG"
if ! launch_at "$MI2ROOT" mb; then
    bad "p51: second mixed-config instance maps"
    exit 1
fi
WMB="$NEW_WIN"
PMB="$LAUNCHED_PID"
goto "$WMA" "$BASE/cookie.html?tag=mb1"
check "p51: the first mixed-config instance sets the cookie (mb1=set)" wait_for 10 report_grep "cookie-mb1=set"
check "p51: that cookie reached the profile's on-disk cookie store" wait_for 10 grep -q altrum_e2e "$MI2COOKIES"
# Make the pending marker impossible to write: a non-empty directory in its
# place makes the atomic rename fail. Closing must keep the window open.
mkdir -p "$MI2PEND/blocker"
palette_run "$WMA" "close window"
sleep 1.5
check "p51: a close that cannot record its clear request keeps the window open" bash -c 'kill -0 "$0" 2>/dev/null && [ -d "$1" ]' "$PMA" "$MI2PEND"
rm -rf "$MI2PEND"
palette_run "$WMA" "close window"
check "p51: after the marker can be written the first window exits without clearing" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PMA"
check "p51: the first window recorded the pending clear request" wait_for 6 test -f "$MI2PEND"
sleep 1.0
check "p51: the first window's exit without clearing left the on-disk cookie store alone" grep -q altrum_e2e "$MI2COOKIES"
goto "$WMB" "$BASE/cookie.html?tag=mb2"
goto "$WMB" "$BASE/cookie.html?tag=mb2b"
check "p51: the second (clear-on-exit off) window keeps its own cookie while it runs (mb2b=had)" wait_for 10 report_grep "cookie-mb2b=had"
check "p51: the on-disk cookie store is still present while that window runs" grep -q altrum_e2e "$MI2COOKIES"
palette_run "$WMB" "close window"
check "p51: the last window honours the pending request even with its own clear-on-exit off, then exits" wait_for 15 bash -c '! kill -0 "$0" 2>/dev/null' "$PMB"
check "p51: the pending marker is removed after that clear" wait_for 6 bash -c '! [ -e "$0" ]' "$MI2PEND"
check "p51: the pending clear removed the cookie from the on-disk store" wait_for 6 bash -c '! grep -q altrum_e2e "$0" 2>/dev/null' "$MI2COOKIES"
if ! launch_at "$MI2ROOT" mc; then
    bad "p51: relaunch after the pending clear maps"
    exit 1
fi
WMC="$NEW_WIN"
PMC="$LAUNCHED_PID"
goto "$WMC" "$BASE/cookie.html?tag=mb3"
check "p51: the pending clear removed the cookie (mb3=set)" wait_for 10 report_grep "cookie-mb3=set"
palette_run "$WMC" "close window"
check "p51: the mixed-config follow-up instance closes cleanly" wait_for 15 bash -c '! kill -0 "$0" 2>/dev/null' "$PMC"
# ===========================================================================
# Phase 3.1: artwork controls and all 26 modes, cross-instance permission
# revocation, withdrawn prompts and embedded-frame requests
# ===========================================================================
count_report() { grep -xc "$1" "$REPORT" 2>/dev/null || true; }

# --- artwork controls: valid new fields and per-mode parameters survive a
# save; invalid values are rejected by Rust validation and repaired ----------
Q1ROOT="$TMP/q1"
Q1CFG="$Q1ROOT/config/altrum/config.toml"
mkdir -p "$Q1ROOT/config/altrum" "$Q1ROOT/data" "$Q1ROOT/home"
cat > "$Q1CFG" <<'EOF'
[artwork]
enabled = true
mode = "ocean"
speed = 1.25
intensity = 1.3
accent = true
accent_color = "#44DDAA"
fps = 9
reduced_motion = "slow"
amplitude_pct = 40
horizon_pct = 60
shuffle_on_launch = false

[artwork.params]
"ocean.swell" = 1.6
"aquarium.fish" = 99
"pipes.turns" = 0.4
"glass.shine" = 1.0
"matrix.fall" = "fast"
EOF
chmod 600 "$Q1CFG"
if ! launch_at "$Q1ROOT" q1; then
    bad "p31: window maps with the Phase 3.1 artwork config"
    exit 1
fi
WQ1="$NEW_WIN"
PQ1="$LAUNCHED_PID"
check "p31: loading custom artwork controls and parameters does not rewrite the file" bash -c 'grep -qx "intensity = 1.3" "$0" && grep -qx "accent_color = \"#44DDAA\"" "$0" && grep -qx "reduced_motion = \"slow\"" "$0" && grep -qx "\"aquarium.fish\" = 99" "$0"' "$Q1CFG"
palette_run "$WQ1" "theme: amber"
check "p31: a settings save keeps every validated artwork control" wait_for 8 bash -c '
    f="$0"
    grep -qx "mode = \"ocean\"" "$f" && grep -qx "speed = 1.25" "$f" && grep -qx "intensity = 1.3" "$f" &&
    grep -qx "accent = true" "$f" && grep -qx "accent_color = \"#44ddaa\"" "$f" && grep -qx "fps = 9" "$f" &&
    grep -qx "reduced_motion = \"slow\"" "$f" && grep -qx "amplitude_pct = 40" "$f" &&
    grep -qx "horizon_pct = 60" "$f" && grep -qx "shuffle_on_launch = false" "$f"' "$Q1CFG"
check "p31: valid per-mode parameters for new and original modes survive the save" bash -c 'grep -qx "\"ocean.swell\" = 1.6" "$0" && grep -qx "\"pipes.turns\" = 0.4" "$0"' "$Q1CFG"
check "p31: out-of-range, unknown and non-numeric parameters are dropped on save" bash -c '! grep -q "aquarium.fish" "$0" && ! grep -q "glass.shine" "$0" && ! grep -q "matrix.fall" "$0" && grep -q "^\[artwork.params\]$" "$0"' "$Q1CFG"
check "p31: saving the artwork controls also saved the theme change" grep -qx 'name = "amber"' "$Q1CFG"
palette_run "$WQ1" "close window"
check "p31: the artwork control instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ1"

Q2ROOT="$TMP/q2"
Q2CFG="$Q2ROOT/config/altrum/config.toml"
mkdir -p "$Q2ROOT/config/altrum" "$Q2ROOT/data" "$Q2ROOT/home"
cat > "$Q2CFG" <<'EOF'
[artwork]
enabled = true
mode = "sphere"
speed = 9.0
intensity = 9.0
accent_color = "blue"
fps = 99
reduced_motion = "wobble"
amplitude_pct = 99
horizon_pct = 5

[artwork.params]
"sphere.count" = 1
"moire.interference" = 0.01
EOF
chmod 600 "$Q2CFG"
if ! launch_at "$Q2ROOT" q2; then
    bad "p31: window maps with invalid artwork values on disk"
    exit 1
fi
WQ2="$NEW_WIN"
PQ2="$LAUNCHED_PID"
check "p31: invalid artwork values stay on disk until something is saved" bash -c 'grep -qx "intensity = 9.0" "$0" && grep -qx "reduced_motion = \"wobble\"" "$0"' "$Q2CFG"
palette_run "$WQ2" "theme: amber"
check "p31: an invalid file is repaired to defaults for every out-of-range artwork control on save" wait_for 8 bash -c '
    f="$0"
    grep -qx "mode = \"sphere\"" "$f" && grep -qx "speed = 1.0" "$f" && grep -qx "intensity = 1.0" "$f" &&
    grep -qx "accent_color = \"\"" "$f" && grep -qx "fps = 12" "$f" && grep -qx "reduced_motion = \"pause\"" "$f" &&
    grep -qx "amplitude_pct = 34" "$f" && grep -qx "horizon_pct = 63" "$f"' "$Q2CFG"
check "p31: out-of-range mode parameters are dropped on save" bash -c '! grep -q "sphere.count" "$0" && ! grep -q "moire.interference" "$0"' "$Q2CFG"
palette_run "$WQ2" "close window"
check "p31: the invalid-config instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ2"

# --- shuffle on launch: a saved Static placeholder becomes a random animated
# mode as soon as the window's first state arrives --------------------------
Q3ROOT="$TMP/q3"
Q3CFG="$Q3ROOT/config/altrum/config.toml"
mkdir -p "$Q3ROOT/config/altrum" "$Q3ROOT/data" "$Q3ROOT/home"
cat > "$Q3CFG" <<'EOF'
[artwork]
enabled = true
mode = "static"
shuffle_on_launch = true
speed = 1.25

[artwork.params]
"matrix.fall" = 2.5
EOF
chmod 600 "$Q3CFG"
if ! launch_at "$Q3ROOT" q3; then
    bad "p31: window maps with shuffle-on-launch enabled"
    exit 1
fi
WQ3="$NEW_WIN"
PQ3="$LAUNCHED_PID"
check "p31: shuffle-on-launch replaces the Static placeholder at startup" wait_for 10 bash -c 'f="$0"; ! grep -qx "mode = \"static\"" "$f" && grep -qE "^mode = \"[a-z]+\"$" "$f"' "$Q3CFG"
SAVED_SHUFFLE="$(sed -n 's/^mode = "\(.*\)"$/\1/p' "$Q3CFG" | head -1)"
check "p31: the shuffled mode is one of the 25 animated catalog modes" bash -c 'case "$1" in horizon|radar|stars|matrix|hyperspace|torus|waves|terrain|vortex|rain|fire|plasma|life|glitch|orbit|fractal|tunnel|aurora|moire|wireframe|sphere|ocean|city|pipes|aquarium) exit 0 ;; esac; exit 1' _ "$SAVED_SHUFFLE"
check "p31: shuffle-on-launch and custom artwork settings survive its save" bash -c 'grep -qx "shuffle_on_launch = true" "$0" && grep -qx "speed = 1.25" "$0" && grep -qx "\"matrix.fall\" = 2.5" "$0"' "$Q3CFG"
palette_run "$WQ3" "close window"
check "p31: the shuffle instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ3"

# --- every artwork mode starts on the new-tab page and keeps running --------
# art_mode_runs <mode>: launch in a throw-away profile with that mode selected,
# wait for the window, let the animation run for a few seconds, then stop it.
# Fails when no window maps, the process exits or it panics.
art_mode_runs() {
    local mode="$1"
    local root="$TMP/q6/$mode" pid win
    mkdir -p "$root/config/altrum" "$root/data" "$root/home"
    printf '[artwork]\nenabled = true\nmode = "%s"\n' "$mode" > "$root/config/altrum/config.toml"
    chmod 600 "$root/config/altrum/config.toml"
    XDG_CONFIG_HOME="$root/config" XDG_DATA_HOME="$root/data" HOME="$root/home" \
        XDG_SESSION_TYPE=x11 "$BIN" > "$root/altrum.log" 2>&1 < /dev/null &
    pid=$!
    win="$(window_of_pid "$pid")"
    if [ -z "$win" ]; then
        echo "$mode: no window mapped" >&2
        kill -KILL "$pid" 2>/dev/null
        return 1
    fi
    sleep 2.4
    if ! kill -0 "$pid" 2>/dev/null; then
        echo "$mode: exited early" >&2
        cat "$root/altrum.log" >&2
        return 1
    fi
    if grep -qiE 'panicked|fatal' "$root/altrum.log"; then
        echo "$mode: panic in log" >&2
        cat "$root/altrum.log" >&2
        kill -KILL "$pid" 2>/dev/null
        return 1
    fi
    kill -TERM "$pid" 2>/dev/null
    if ! wait_for 6 bash -c '! kill -0 "$0" 2>/dev/null' "$pid"; then
        kill -KILL "$pid" 2>/dev/null
    fi
    return 0
}
for ART_MODE in horizon radar stars static matrix hyperspace torus waves terrain vortex rain fire plasma life glitch orbit fractal tunnel aurora moire wireframe sphere ocean city pipes aquarium; do
    check "p31: artwork mode $ART_MODE starts on the new-tab page and stays up" art_mode_runs "$ART_MODE"
done

# --- permissions across instances: a decision revoked (or stored) by another
# instance is honoured by a running instance on its very next request ------
Q4ROOT="$TMP/q4"
Q4DB="$Q4ROOT/data/altrum/altrum.db"
mkdir -p "$Q4ROOT/config/altrum" "$Q4ROOT/data" "$Q4ROOT/home"
G0="$(count_report 'notify=granted')"
D0="$(count_report 'notify=denied')"
if ! launch_at "$Q4ROOT" q4a; then
    bad "p31: first permissions instance maps with a fresh profile"
    exit 1
fi
WA="$NEW_WIN"
PA="$LAUNCHED_PID"
check "p31: the first permissions instance starts on the new-tab page" wait_for 6 title_is "$WA" "altrum"
goto "$WA" "$BASE/perm-notify.html?flow=p31-allow"
check "p31: notify fixture loads in the first instance" wait_for 10 title_is "$WA" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WA"
sleep 1.0
"$XD" key --clearmodifiers shift+Tab
sleep 0.25
"$XD" key --clearmodifiers Return
check "p31: the first instance stores always-allow after a prompt" wait_for 8 sqlite_is "$Q4DB" \
    "SELECT origin || '|' || kind || '|' || decision FROM permissions" "$BASE|notifications|allow"
check "p31: the page was granted" wait_for 8 report_is 'notify=granted' "$((G0 + 1))"

if ! launch_at "$Q4ROOT" q4b; then
    bad "p31: second permissions instance maps on the same profile"
    exit 1
fi
WB3="$NEW_WIN"
QB3="$LAUNCHED_PID"
check "p31: the second instance registers alongside the first" wait_for 8 sqlite_is "$Q4DB" 'SELECT count(*) FROM instances' "2"

# Another instance revokes the stored allow while the first one keeps running.
sqlite_exec "$Q4DB" "DELETE FROM permissions WHERE origin = '$BASE' AND kind = 'notifications'"
goto "$WA" "$BASE/perm-notify.html?flow=p31-revoked"
check "p31: fixture reloads after the decision was revoked elsewhere" wait_for 10 title_is "$WA" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WA"
sleep 1.3
check "p31: a revoked decision is not used again without a restart (the page has to wait for a prompt)" test "$(count_report 'notify=granted')" = "$((G0 + 1))"
"$XD" key --clearmodifiers Escape
check "p31: Escape denies the fresh prompt raised after the revocation" wait_for 8 report_is 'notify=denied' "$((D0 + 1))"
check "p31: the one-off denial stores no decision" test "$(sqlite_val "$Q4DB" 'SELECT count(*) FROM permissions')" = "0"

# And the other direction: an allow stored elsewhere is picked up at once.
sqlite_exec "$Q4DB" "INSERT INTO permissions (origin, kind, decision, updated_at) VALUES ('$BASE', 'notifications', 'allow', $(date +%s))"
goto "$WA" "$BASE/perm-notify.html?flow=p31-restored"
check "p31: fixture reloads after an allow was stored elsewhere" wait_for 10 title_is "$WA" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WA"
check "p31: an allow stored by another instance is honoured without a restart or a prompt" wait_for 8 report_is 'notify=granted' "$((G0 + 2))"

# Remove that temporary allow again. The withdrawn-prompt scenario below
# needs a request that has no stored decision and therefore really waits for
# a prompt; with the allow still in place the page would be granted at once.
sqlite_exec "$Q4DB" "DELETE FROM permissions WHERE origin = '$BASE' AND kind = 'notifications'"
check "p31: the temporary allow is removed before the withdrawn-prompt check" test "$(sqlite_val "$Q4DB" 'SELECT count(*) FROM permissions')" = "0"

# An unanswered prompt is withdrawn when the page navigates away: nothing is
# stored, and the next request raises its own prompt that answers normally.
goto "$WA" "$BASE/perm-notify.html?flow=p31-stale"
check "p31: fixture loads for the withdrawn-prompt check" wait_for 10 title_is "$WA" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WA"
sleep 1.3
check "p31: an unanswered request neither grants nor denies by itself" bash -c '[ "$(grep -xc "notify=granted" "$1")" = "$2" ] && [ "$(grep -xc "notify=denied" "$1")" = "$3" ]' _ "$REPORT" "$((G0 + 2))" "$((D0 + 1))"
goto "$WA" "$BASE/target.html"
check "p31: navigating away while the prompt is open loads the other page" wait_for 10 title_is "$WA" "Altrum Redirect Target — altrum"
sleep 1.0
check "p31: the withdrawn request leaves no grant or denial behind" bash -c '[ "$(grep -xc "notify=granted" "$1")" = "$2" ] && [ "$(grep -xc "notify=denied" "$1")" = "$3" ]' _ "$REPORT" "$((G0 + 2))" "$((D0 + 1))"
check "p31: the withdrawn prompt stored no permission" test "$(sqlite_val "$Q4DB" 'SELECT count(*) FROM permissions')" = "0"
goto "$WA" "$BASE/perm-notify.html?flow=p31-stale2"
check "p31: fixture reloads for a second unanswered request" wait_for 10 title_is "$WA" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WA"
sleep 1.3
check "p31: a request after the withdrawal waits for a fresh answer" bash -c '[ "$(grep -xc "notify=granted" "$1")" = "$2" ] && [ "$(grep -xc "notify=denied" "$1")" = "$3" ]' _ "$REPORT" "$((G0 + 2))" "$((D0 + 1))"
"$XD" key --clearmodifiers Escape
check "p31: Escape answers that fresh prompt (the withdrawn one is gone)" wait_for 8 report_is 'notify=denied' "$((D0 + 2))"

palette_run "$WA" "close window"
check "p31: the first permissions instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PA"
palette_run "$WB3" "close window"
check "p31: the second permissions instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$QB3"

# --- a permission request from a page with an embedded frame is denied
# outright: WebKitGTK attributes it to the top-level view, so the origin
# cannot be pinned down and no prompt may be shown --------------------------
Q5ROOT="$TMP/q7"
Q5DB="$Q5ROOT/data/altrum/altrum.db"
mkdir -p "$Q5ROOT/config/altrum" "$Q5ROOT/data" "$Q5ROOT/home"
if ! launch_at "$Q5ROOT" q7; then
    bad "p31: embedded-frame instance maps with a fresh profile"
    exit 1
fi
WQ5="$NEW_WIN"
PQ5="$LAUNCHED_PID"
check "p31: the embedded-frame instance starts on the new-tab page" wait_for 6 title_is "$WQ5" "altrum"
G5="$(count_report 'notify=granted')"
D5="$(count_report 'notify=denied')"
goto "$WQ5" "$BASE/perm-iframe.html"
check "p31: the embedded-frame notify fixture loads" wait_for 10 title_is "$WQ5" "Altrum Iframe Notify Fixture — altrum"
sleep 0.5
click_site "$WQ5"
check "p31: a request from a page with an embedded frame is denied automatically" wait_for 8 report_is 'notify=denied' "$((D5 + 1))"
check "p31: the embedded-frame denial stores no permission" test "$(sqlite_val "$Q5DB" 'SELECT count(*) FROM permissions')" = "0"
check "p31: the embedded-frame request was never granted" test "$(count_report 'notify=granted')" = "$G5"
palette_run "$WQ5" "close window"
check "p31: the embedded-frame instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ5"

# ===========================================================================
# Phase 4: permission hardening (embedded multi-origin frames, frames added
# or removed after load, a page that stalls its main thread, request floods,
# navigation and tab close while a prompt is pending) and artwork
# performance settings round-trip.
# ===========================================================================
Q6ROOT="$TMP/q8"
Q6DB="$Q6ROOT/data/altrum/altrum.db"
mkdir -p "$Q6ROOT/config/altrum" "$Q6ROOT/data" "$Q6ROOT/home"
if ! launch_at "$Q6ROOT" q8; then
    bad "p4: permission-hardening instance maps with a fresh profile"
    exit 1
fi
WQ6="$NEW_WIN"
PQ6="$LAUNCHED_PID"
check "p4: the permission-hardening instance starts on the new-tab page" wait_for 6 title_is "$WQ6" "altrum"

# --- a request from a cross-origin frame that itself embeds another frame is
# refused without any prompt and stores nothing ------------------------------
GF0="$(count_report 'geo-frame=denied-1')"
GG0="$(count_report 'geo-frame=granted')"
goto "$WQ6" "$BASE/perm-cross.html"
check "p4: cross-origin nested-frame fixture loads" wait_for 10 title_is "$WQ6" "Altrum Cross Frame Fixture — altrum"
sleep 0.6
click_site "$WQ6"
check "p4: a request from a cross-origin nested frame is denied without a prompt" wait_for 8 report_is 'geo-frame=denied-1' "$((GF0 + 1))"
check "p4: the multi-origin frame request was never granted" test "$(count_report 'geo-frame=granted')" = "$GG0"
check "p4: the multi-origin frame denial stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"

# --- a frame inserted after load and just before the request still counts as
# an embedded frame: refused outright -----------------------------------------
DA0="$(count_report 'dyn-add=denied')"
goto "$WQ6" "$BASE/perm-dynamic.html?mode=add"
check "p4: dynamic-frame fixture loads in add mode" wait_for 10 title_is "$WQ6" "Altrum Dynamic Frame Fixture — altrum"
sleep 0.5
click_site "$WQ6"
check "p4: a frame inserted right before the request triggers the automatic denial" wait_for 8 report_is 'dyn-add=denied' "$((DA0 + 1))"
check "p4: the inserted-frame denial stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"

# --- a frame removed before the request makes the page eligible again: the
# request waits for a prompt that Escape then denies --------------------------
DR0="$(count_report 'dyn-remove=denied')"
goto "$WQ6" "$BASE/perm-dynamic.html?mode=remove"
check "p4: dynamic-frame fixture loads in remove mode" wait_for 10 title_is "$WQ6" "Altrum Dynamic Frame Fixture — altrum"
sleep 0.5
click_site "$WQ6"
sleep 2.0
check "p4: after the frame is removed the request waits for an answer instead of being denied" test "$(count_report 'dyn-remove=denied')" = "$DR0"
press "$WQ6" Escape
check "p4: Escape answers the prompt of the page whose frame was removed" wait_for 8 report_is 'dyn-remove=denied' "$((DR0 + 1))"
check "p4: the answered prompt stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"

# --- a page that blocks its own main thread cannot stall the safety probe:
# the request is refused at the deadline --------------------------------------
BZ0="$(count_report 'busy=denied')"
BG0="$(count_report 'busy=granted')"
goto "$WQ6" "$BASE/perm-busy.html"
check "p4: busy-page fixture loads" wait_for 10 title_is "$WQ6" "Altrum Busy Page Fixture — altrum"
sleep 0.5
click_site "$WQ6"
check "p4: a request whose safety probe cannot be answered in time is denied at the deadline" wait_for 10 report_is 'busy=denied' "$((BZ0 + 1))"
check "p4: the timed-out request was never granted" test "$(count_report 'busy=granted')" = "$BG0"
check "p4: the timed-out request stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"
check "p4: the window survives the stalled page and stays responsive" wait_for 8 bash -c 'kill -0 "$0" 2>/dev/null' "$PQ6"

# --- eight requests from one click. WebKitGTK coalesces concurrent
# Notification permission requests from one page: the duplicates are refused
# at once (observed: seven denied, one waiting) and only one prompt is ever
# pending, so a page cannot stack prompts. Escape answers the one waiting
# prompt and every request ends denied, with nothing stored or granted -----
SP0="$(count_report 'spam=denied')"
goto "$WQ6" "$BASE/perm-spam.html"
check "p4: request-flood fixture loads" wait_for 10 title_is "$WQ6" "Altrum Permission Spam Fixture — altrum"
sleep 0.5
click_site "$WQ6"
sleep 1.5
check "p4: a flood of eight requests stacks at most one waiting prompt (some are refused at once)" \
    bash -c 'n=$(grep -xc "spam=denied" "$1"); [ "$n" -gt "$2" ] && [ "$n" -lt "$(( $2 + 8 ))" ]' _ "$REPORT" "$SP0"
check "p4: nothing is granted while the one prompt waits for an answer" test "$(count_report 'spam=granted')" = "0"
press "$WQ6" Escape
check "p4: Escape answers the one waiting prompt and all eight requests end denied" wait_for 8 report_is 'spam=denied' "$((SP0 + 8))"
check "p4: the flood stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"
check "p4: the flood never granted anything" test "$(count_report 'spam=granted')" = "0"

# --- the page navigates away on its own while its prompt is pending: the
# request is withdrawn silently and nothing is stored -------------------------
NV0="$(count_report 'dyn-nav=denied')"
NG0="$(count_report 'dyn-nav=granted')"
goto "$WQ6" "$BASE/perm-dynamic.html?mode=nav"
check "p4: dynamic-frame fixture loads in nav mode" wait_for 10 title_is "$WQ6" "Altrum Dynamic Frame Fixture — altrum"
sleep 0.5
click_site "$WQ6"
check "p4: the page navigates itself away while its prompt is pending" wait_for 10 title_is "$WQ6" "Altrum Redirect Target — altrum"
sleep 1.0
check "p4: the abandoned request grants and denies nothing" bash -c '[ "$(grep -xc "dyn-nav=denied" "$1")" = "$2" ] && [ "$(grep -xc "dyn-nav=granted" "$1")" = "$3" ]' _ "$REPORT" "$NV0" "$NG0"
check "p4: navigation while pending stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"

# --- closing the tab while its prompt is pending: the view is destroyed and
# the pending request is denied by Altrum, so the closing page can see
# "denied" just before it goes away but never a grant; nothing is stored,
# the window keeps working and the next prompt answers normally -------------
press "$WQ6" ctrl+t
sleep 0.8
goto "$WQ6" "$BASE/perm-dynamic.html?mode=close"
check "p4: dynamic-frame fixture loads in close mode on a second tab" wait_for 10 title_is "$WQ6" "Altrum Dynamic Frame Fixture — altrum"
sleep 0.5
click_site "$WQ6"
sleep 1.6
press "$WQ6" ctrl+w
check "p4: closing the tab with a pending prompt returns to the other tab" wait_for 8 title_is "$WQ6" "Altrum Redirect Target — altrum"
sleep 0.8
check "p4: the closed tab's request is never granted (at most a denial from the closing page)" \
    bash -c '[ "$(grep -c "^dyn-close=granted" "$1")" = "0" ] && [ "$(grep -c "^dyn-close=" "$1")" = "$(grep -c "^dyn-close=denied" "$1")" ]' _ "$REPORT"
check "p4: closing the tab with a pending prompt stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"
check "p4: the window is still alive after the tab with the pending prompt was closed" bash -c 'kill -0 "$0" 2>/dev/null' "$PQ6"
ND0="$(count_report 'notify=denied')"
goto "$WQ6" "$BASE/perm-notify.html?flow=p4-after-close"
check "p4: notify fixture loads after the pending tab was closed" wait_for 10 title_is "$WQ6" "Altrum Notify Fixture — altrum"
sleep 0.4
click_site "$WQ6"
sleep 1.5
check "p4: the next request waits for a prompt (the closed tab's prompt is gone)" test "$(count_report 'notify=denied')" = "$ND0"
press "$WQ6" Escape
check "p4: Escape answers that prompt normally, so the queue is not stuck" wait_for 8 report_is 'notify=denied' "$((ND0 + 1))"
check "p4: the answered prompt stored no permission" test "$(sqlite_val "$Q6DB" 'SELECT count(*) FROM permissions')" = "0"
palette_run "$WQ6" "close window"
check "p4: the permission-hardening instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ6"

# --- artwork performance preset and render scale survive loading without a
# rewrite and a settings save; out-of-range stored values fall back ---------
Q8ROOT="$TMP/q9"
Q8CFG="$Q8ROOT/config/altrum/config.toml"
mkdir -p "$Q8ROOT/config/altrum" "$Q8ROOT/data" "$Q8ROOT/home"
cat > "$Q8CFG" <<'EOF'
[artwork]
mode = "ocean"
fps = 10
performance = "custom"
render_scale = 0.6
EOF
chmod 600 "$Q8CFG"
if ! launch_at "$Q8ROOT" q9; then
    bad "p4: artwork performance config instance maps"
    exit 1
fi
WQ8="$NEW_WIN"
PQ8="$LAUNCHED_PID"
check "p4: artwork performance config instance starts on the new-tab page" wait_for 8 title_is "$WQ8" "altrum"
check "p4: loading the artwork performance config does not rewrite the file" bash -c 'grep -qx "performance = \"custom\"" "$0" && grep -qx "render_scale = 0.6" "$0"' "$Q8CFG"
palette_run "$WQ8" "theme: amber"
check "p4: a settings save keeps the artwork performance preset and render scale" wait_for 8 bash -c 'grep -qx "performance = \"custom\"" "$0" && grep -qx "render_scale = 0.6" "$0" && grep -qx "fps = 10" "$0"' "$Q8CFG"
palette_run "$WQ8" "close window"
check "p4: the artwork performance config instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ8"

Q9ROOT="$TMP/q10"
Q9CFG="$Q9ROOT/config/altrum/config.toml"
mkdir -p "$Q9ROOT/config/altrum" "$Q9ROOT/data" "$Q9ROOT/home"
cat > "$Q9CFG" <<'EOF'
[artwork]
performance = "turbo"
render_scale = 2.0
EOF
chmod 600 "$Q9CFG"
if ! launch_at "$Q9ROOT" q10; then
    bad "p4: invalid artwork performance config instance maps"
    exit 1
fi
WQ9="$NEW_WIN"
PQ9="$LAUNCHED_PID"
check "p4: invalid artwork performance config instance starts on the new-tab page" wait_for 8 title_is "$WQ9" "altrum"
palette_run "$WQ9" "theme: amber"
check "p4: invalid performance values are repaired to the defaults on the next save" wait_for 8 bash -c 'grep -qx "performance = \"balanced\"" "$0" && grep -qx "render_scale = 1.0" "$0"' "$Q9CFG"
palette_run "$WQ9" "close window"
check "p4: the invalid artwork performance config instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PQ9"

# ===========================================================================
# Phase 5: document-bound permission lifecycle and fail-closed stored
# decisions. A request belongs to the document generation that asked: a
# same-origin navigation or reload before the frame probe finishes, or while
# the prompt is on screen, must leave nothing granted, prompted or stored.
# When the profile database cannot be read, a cached "allow" must not be
# used; once the database is readable again requests ask normally.
# ===========================================================================
P5ROOT="$TMP/q11"
P5DB="$P5ROOT/data/altrum/altrum.db"
mkdir -p "$P5ROOT/config/altrum" "$P5ROOT/data" "$P5ROOT/home"
if ! launch_at "$P5ROOT" q11; then
    bad "p5: permission-lifecycle instance maps with a fresh profile"
    exit 1
fi
WP5="$NEW_WIN"
PP5="$LAUNCHED_PID"
check "p5: the permission-lifecycle instance starts on the new-tab page" wait_for 6 title_is "$WP5" "altrum"

# --- same-origin navigation before the frame probe finishes: the request
# belonged to the document that navigated away, so nothing is stored, shown
# or granted for the new page ------------------------------------------------
NSG="$(count_report 'nav-same=granted')"
goto "$WP5" "$BASE/perm-nav.html?to=same"
check "p5: same-origin navigation fixture loads" wait_for 10 title_is "$WP5" "Altrum Permission Navigation Fixture — altrum"
sleep 0.4
click_site "$WP5"
check "p5: the page replaces itself with another same-origin page while the request is in flight" wait_for 10 title_is "$WP5" "Altrum Redirect Target — altrum"
sleep 1.6
check "p5: the replaced document's request stored no permission" test "$(sqlite_val "$P5DB" 'SELECT count(*) FROM permissions')" = "0"
check "p5: the replaced document's request was never granted" test "$(count_report 'nav-same=granted')" = "$NSG"

# --- same-origin reload before the probe finishes, then a fresh request from
# the new document: the stale request must not linger behind the new one ----
NRG="$(count_report 'nav-reload=granted')"
goto "$WP5" "$BASE/perm-nav.html?to=reload"
check "p5: reload fixture loads" wait_for 10 title_is "$WP5" "Altrum Permission Navigation Fixture — altrum"
sleep 0.4
click_site "$WP5"
sleep 1.8
check "p5: the immediate same-origin reload never grants the request" test "$(count_report 'nav-reload=granted')" = "$NRG"
check "p5: the immediate same-origin reload stored no permission" test "$(sqlite_val "$P5DB" 'SELECT count(*) FROM permissions')" = "0"
NRD_BEFORE="$(count_report 'nav-reload=denied')"
click_site "$WP5"
sleep 1.5
check "p5: a fresh request after the reload is not answered by anything stale" test "$(count_report 'nav-reload=granted')" = "$NRG"
check "p5: the fresh request waits for an answer instead of being denied by the old reload" test "$(count_report 'nav-reload=denied')" = "$NRD_BEFORE"
press "$WP5" Escape
check "p5: Escape answers exactly the fresh prompt raised after the reload" wait_for 8 report_is 'nav-reload=denied' "$((NRD_BEFORE + 1))"
check "p5: the answered prompt stored no permission" test "$(sqlite_val "$P5DB" 'SELECT count(*) FROM permissions')" = "0"

# --- the prompt is on screen and the page navigates itself away (same
# origin) 900 ms later: the answer can no longer reach the new document -----
goto "$WP5" "$BASE/perm-nav.html?to=delay"
check "p5: delayed-navigation fixture loads" wait_for 10 title_is "$WP5" "Altrum Permission Navigation Fixture — altrum"
sleep 0.4
NDG_BEFORE="$(count_report 'nav-delay=granted')"
click_site "$WP5"
sleep 1.2
check "p5: the page navigates away while its prompt is on screen" wait_for 10 title_is "$WP5" "Altrum Redirect Target — altrum"
sleep 1.0
check "p5: the abandoned prompt stored no permission" test "$(sqlite_val "$P5DB" 'SELECT count(*) FROM permissions')" = "0"
check "p5: the abandoned prompt was never granted" test "$(count_report 'nav-delay=granted')" = "$NDG_BEFORE"

# --- fail closed when the profile database cannot be read: a stored allow
# this window has already seen is deleted behind its back, then the database
# is locked EXCLUSIVE. The next request must be denied, not granted from the
# stale in-memory copy. After the lock is released a fresh request prompts ---
sqlite_exec "$P5DB" "INSERT INTO permissions (origin, kind, decision, updated_at) VALUES ('$BASE', 'notifications', 'allow', $(date +%s))"
LG="$(count_report 'notify=granted')"
LD="$(count_report 'notify=denied')"
goto "$WP5" "$BASE/perm-notify.html?flow=p5-warm"
check "p5: notify fixture loads with a stored allow in the database" wait_for 10 title_is "$WP5" "Altrum Notify Fixture — altrum"
sleep 0.3
click_site "$WP5"
check "p5: the stored allow is used before the lock (this window now has it cached)" wait_for 8 report_is 'notify=granted' "$((LG + 1))"
goto "$WP5" "$BASE/perm-notify.html?flow=p5-locked"
check "p5: notify fixture reloads (this refresh still sees the stored allow)" wait_for 10 title_is "$WP5" "Altrum Notify Fixture — altrum"
sleep 0.3
sqlite_exec "$P5DB" "DELETE FROM permissions"
python3 - "$P5DB" > "$TMP/p5-lock.log" 2>&1 <<'PY' &
import sqlite3, sys, time
con = sqlite3.connect(sys.argv[1], timeout=10, isolation_level=None)
con.execute("BEGIN EXCLUSIVE")
print("locked", flush=True)
time.sleep(7)
con.execute("ROLLBACK")
con.close()
PY
LOCKPID=$!
check "p5: the exclusive database lock is held" wait_for 5 grep -q locked "$TMP/p5-lock.log"
click_site "$WP5"
# The refresh waits busy_timeout (3 s) for the lock, fails, and the request
# is denied with an explanation instead of being granted from the cache.
check "p5: with the database locked a request is denied instead of using the stale cached allow" wait_for 12 report_is 'notify=denied' "$((LD + 1))"
check "p5: nothing was granted while the database was locked" test "$(count_report 'notify=granted')" = "$((LG + 1))"
wait "$LOCKPID" 2>/dev/null || true
sleep 0.8
check "p5: the locked-database denial stored no permission" test "$(sqlite_val "$P5DB" 'SELECT count(*) FROM permissions')" = "0"
click_site "$WP5"
sleep 1.6
check "p5: after the lock is released the next request waits for a prompt instead of being granted" test "$(count_report 'notify=granted')" = "$((LG + 1))"
press "$WP5" Escape
check "p5: Escape answers the recovered prompt and that denial is reported too" wait_for 8 report_is 'notify=denied' "$((LD + 2))"
check "p5: the recovered prompt stored no permission" test "$(sqlite_val "$P5DB" 'SELECT count(*) FROM permissions')" = "0"
palette_run "$WP5" "close window"
check "p5: the permission-lifecycle instance closes cleanly" wait_for 10 bash -c '! kill -0 "$0" 2>/dev/null' "$PP5"
echo
echo "passed: $PASS  failed: $FAIL"
[ "$FAIL" -eq 0 ]
