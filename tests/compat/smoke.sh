#!/usr/bin/env bash
# Altrum public-site compatibility smoke check (manual, not part of CI).
#
# Opens ten public sites plus one unresolvable host in a single tab of one
# fresh profile, records for each site the time from Enter until the window
# title first changes (the moment the tab leaves the new-tab page -- not the
# full load time), waits WAIT seconds for the page to finish rendering, saves
# a screenshot and writes results.tsv. Review the screenshots by eye: the
# script cannot tell a rendered page from an error page.
#
# Requirements: a running X display with no other Altrum window on it,
# xdotool, ffmpeg, network access, and the release binary at
# target/release/altrum (or ALTRUM_BIN).
#
# Usage: tests/compat/smoke.sh <outdir>
#   env overrides: DISPLAY (default :0), XDOTOOL (default xdotool),
#                  ALTRUM_BIN, WAIT (default 10), DWELL (error page, default 6)
set -u
OUT="${1:?usage: tests/compat/smoke.sh <outdir>}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${ALTRUM_BIN:-$ROOT/target/release/altrum}"
XD="${XDOTOOL:-xdotool}"
export DISPLAY="${DISPLAY:-:0}"
WAIT="${WAIT:-10}"
DWELL="${DWELL:-6}"
[ -x "$XD" ] || { echo "xdotool not found: $XD (set XDOTOOL)"; exit 1; }
[ -x "$BIN" ] || { echo "altrum binary not found: $BIN (set ALTRUM_BIN)"; exit 1; }
mkdir -p "$OUT"
TMP="$(mktemp -d /tmp/altrum-compat.XXXXXX)"
mkdir -p "$TMP/config" "$TMP/data" "$TMP/home"
XDG_CONFIG_HOME="$TMP/config" XDG_DATA_HOME="$TMP/data" HOME="$TMP/home" XDG_SESSION_TYPE=x11 \
    "$BIN" > "$TMP/altrum.log" 2>&1 < /dev/null &
PID=$!
sleep 0.5
WIN=""
for _ in $(seq 1 100); do
    for w in $("$XD" search --onlyvisible --name altrum 2>/dev/null); do
        wpid="$("$XD" getwindowpid "$w" 2>/dev/null || true)"
        [ "$wpid" = "$PID" ] || continue
        WIN="$w"; break
    done
    [ -n "$WIN" ] && break
    sleep 0.1
done
if [ -z "$WIN" ]; then echo "no window; log:"; cat "$TMP/altrum.log"; kill "$PID" 2>/dev/null; exit 1; fi
echo "win=$WIN pid=$PID profile=$TMP"
"$XD" windowraise "$WIN" >/dev/null 2>&1 || true
"$XD" windowfocus "$WIN" >/dev/null 2>&1 || true
sleep 2

shot() {
    ffmpeg -loglevel error -y -f x11grab -video_size 1400x1000 -i "$DISPLAY" -frames:v 1 "$OUT/$1.png" 2>/dev/null
}

open_url() {
    "$XD" key --clearmodifiers ctrl+l; sleep 0.25
    "$XD" key --clearmodifiers ctrl+a
    "$XD" type --clearmodifiers --delay 12 -- "$1"
}

check_site() {
    local name="$1" url="$2" waited=0 title prev t0 t1 ms
    prev="$("$XD" getwindowname "$WIN" 2>/dev/null || true)"
    open_url "$url"
    t0=$(date +%s%N)
    "$XD" key --clearmodifiers Return
    # Wait (up to 40 s) until the window title changes from the previous page's
    # title to the new one: the first change marks the tab leaving the
    # new-tab page, not the document having finished loading.
    while [ "$waited" -lt 160 ]; do
        sleep 0.25; waited=$((waited + 1))
        title="$("$XD" getwindowname "$WIN" 2>/dev/null || true)"
        [ -z "$title" ] && continue
        [ "$title" = "$prev" ] && continue
        [ "$title" = "altrum" ] && continue
        break
    done
    t1=$(date +%s%N); ms=$(( (t1 - t0) / 1000000 ))
    # Give scripts, images and fonts time to render before the capture.
    sleep "$WAIT"
    title="$("$XD" getwindowname "$WIN" 2>/dev/null || true)"
    shot "$name"
    printf '%s\t%s\t%s\t%s\n' "$name" "$ms" "$title" "$url" >> "$OUT/results.tsv"
    echo "$name ms=$ms title=[$title]"
}

: > "$OUT/results.tsv"
check_site example "https://example.com/"
check_site wikipedia "https://en.wikipedia.org/wiki/WebKit"
check_site mdn "https://developer.mozilla.org/en-US/"
check_site github "https://github.com/"
check_site hackernews "https://news.ycombinator.com/"
check_site debian "https://www.debian.org/"
check_site gnu "https://www.gnu.org/"
check_site duckduckgo "https://html.duckduckgo.com/html/?q=webkitgtk"
check_site w3c "https://www.w3.org/"
check_site lwn "https://lwn.net/"

# An unresolvable host: Altrum should show its error page.
open_url "https://nonexistent.invalid/"
"$XD" key --clearmodifiers Return
sleep "$DWELL"
title="$("$XD" getwindowname "$WIN" 2>/dev/null || true)"
shot "error-invalid"
printf 'error-invalid\t%s\t%s\t%s\n' "-" "$title" "https://nonexistent.invalid/" >> "$OUT/results.tsv"
echo "error-invalid title=[$title]"

kill -TERM "$PID" 2>/dev/null; sleep 1; kill -KILL "$PID" 2>/dev/null
echo "profile kept: $TMP"