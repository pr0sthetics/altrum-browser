#!/usr/bin/env python3
"""Long-duration stability soak for Bowser (release binary) on a nested X display.

Complements tools/memory_bench.py: instead of measuring fixed scenarios it keeps
one profile busy for --seconds and samples memory, CPU, open file descriptors
and responsiveness over time.

What the run does:
  * one normal Bowser window on a fresh profile (default config: artwork on,
    session restore on), with the first tab left on the new-tab page so the
    animated artwork keeps running in the background;
  * active phase (first --active-minutes minutes): repeated navigation through
    the local fixture pages, opening and closing tabs, a private window every
    three minutes (navigated, then closed), the settings page every five
    minutes (opened in a tab, then closed), history rows accumulating
    (bowser.db history count is sampled too);
  * idle phase (the rest): no interaction except one navigation probe every
    two minutes, so memory can settle and be compared with the active phase;
  * normal window close at the end: the window is asked to close the same way
    a window manager does (WM_DELETE), then the script records whether every
    process of that profile exited, whether session.json was written, and the
    final history count.

Every --sample seconds the script records, for the processes whose
environment carries this run's private profile directory (nothing else is
counted): RSS / PSS / USS, per-group PSS (bowser, web, net, gpu, other),
process count, CPU % over the interval, open file descriptors, and for the
bowser process alone RSS/PSS/USS/FD. Nothing contacts the internet.

Usage:
  tools/stability_bench.py [--binary PATH] [--display :98] [--seconds 1800]
                           [--out artifacts/phase5.1-stability.json]
"""
import argparse, json, os, signal, sqlite3, statistics, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import memory_bench as mb  # reuse the /proc, profile and xdotool helpers

CLK = os.sysconf('SC_CLK_TCK')


def parse_args():
    ap = argparse.ArgumentParser()
    ap.add_argument('--binary', default=os.environ.get('BOWSER_BIN') or str(ROOT / 'target/release/bowser'))
    ap.add_argument('--display', default=os.environ.get('BENCH_DISPLAY', ':98'))
    ap.add_argument('--xdotool', default=os.environ.get('XDOTOOL', '/tmp/opencode/xdo/root/usr/bin/xdotool'))
    ap.add_argument('--xdotool-lib', default=os.environ.get('XDOTOOL_LIB', '/tmp/opencode/xdo/root/usr/lib/x86_64-linux-gnu'))
    ap.add_argument('--seconds', type=int, default=1800)
    ap.add_argument('--sample', type=int, default=30)
    ap.add_argument('--active-minutes', type=float, default=10.0)
    ap.add_argument('--out', default=str(ROOT / 'artifacts/phase5.1-stability.json'))
    ap.add_argument('--work', default='/tmp/opencode/stability')
    return ap.parse_args()


def proc_ticks(pid):
    try:
        parts = open('/proc/%d/stat' % pid).read().rsplit(')', 1)[1].split()
        return int(parts[11]) + int(parts[12])  # utime + stime (fields 14, 15)
    except Exception:
        return None


def proc_fds(pid):
    try:
        return len(os.listdir('/proc/%d/fd' % pid))
    except Exception:
        return 0


def mem_mb(kb):
    return round(kb / 1024.0, 1)


def sample(marker, prev_ticks, t0, history_fn):
    now = time.monotonic()
    tot = {'rss': 0, 'pss': 0, 'uss': 0, 'swap': 0, 'procs': 0, 'fds': 0, 'cpu_ticks': 0}
    groups = {}
    ticks = {}
    bow = {'rss_mb': 0.0, 'pss_mb': 0.0, 'uss_mb': 0.0, 'fds': 0, 'procs': 0}
    for pid in mb.own_pids(marker):
        m = mb.proc_mem(pid)
        if m is None:
            continue
        g = mb.group_of(pid)
        tk = proc_ticks(pid)
        fds = proc_fds(pid)
        gg = groups.setdefault(g, {'rss': 0, 'pss': 0, 'uss': 0, 'procs': 0, 'fds': 0})
        for d in (tot, gg):
            d['rss'] += m['rss']; d['pss'] += m['pss']; d['uss'] += m['uss']; d['procs'] += 1; d['fds'] += fds
        tot['swap'] += m['swap']
        if tk is not None:
            ticks[pid] = tk
            tot['cpu_ticks'] += tk
        if g == 'bowser':
            bow['rss_mb'] = mem_mb(m['rss']); bow['pss_mb'] = mem_mb(m['pss']); bow['uss_mb'] = mem_mb(m['uss'])
            bow['fds'] += fds; bow['procs'] += 1
    cpu_pct = 0.0
    if prev_ticks is not None and now > t0:
        dt = now - t0
        delta = 0
        for pid, tk in ticks.items():
            old = prev_ticks.get(pid)
            delta += (tk - old) if old is not None else tk
        cpu_pct = round(100.0 * delta / CLK / dt, 2)
    row = {
        't_s': round(now - START, 1),
        'procs': tot['procs'],
        'rss_mb': mem_mb(tot['rss']), 'pss_mb': mem_mb(tot['pss']), 'uss_mb': mem_mb(tot['uss']), 'swap_mb': mem_mb(tot['swap']),
        'fds': tot['fds'], 'cpu_pct': cpu_pct,
        'bowser': bow,
        'groups': {g: {'pss_mb': mem_mb(v['pss']), 'uss_mb': mem_mb(v['uss']), 'procs': v['procs'], 'fds': v['fds']} for g, v in groups.items()},
        'history_rows': history_fn(),
    }
    return row, ticks


def db_count(path):
    try:
        con = sqlite3.connect('file:%s?mode=ro' % path, uri=True, timeout=1)
        n = con.execute('select count(*) from history').fetchone()[0]
        con.close()
        return n
    except Exception:
        return None


def main():
    global START
    a = parse_args()
    mb.ARGS = a
    mb.XDO_ENV = dict(os.environ, DISPLAY=a.display, LD_LIBRARY_PATH=a.xdotool_lib)
    mb.RESULTS = []
    if not mb.xdo('getdisplaygeometry'):
        print('display %s is not available' % a.display, file=sys.stderr)
        sys.exit(2)
    work = Path(a.work); work.mkdir(parents=True, exist_ok=True)
    rep = work / 'report.txt'; ready = work / 'ready.txt'
    for f in (rep, ready):
        if f.exists(): f.unlink()
    srv = subprocess.Popen([sys.executable, str(ROOT / 'tests/e2e/server.py'), '--report', str(rep), '--ready', str(ready)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        if ready.exists() and ready.read_text().strip(): break
        time.sleep(0.05)
    port = [l.split('=')[1] for l in ready.read_text().splitlines() if l.startswith('http=')][0]
    base = 'http://127.0.0.1:' + port
    print('stability: fixture', base, 'display', a.display, 'seconds', a.seconds, 'active-min', a.active_minutes, flush=True)
    d = mb.make_profile('soak')
    marker = str(d)
    db = d / 'data' / 'bowser' / 'bowser.db'
    history = lambda: db_count(db)
    events = []
    samples = []
    try:
        p, win = mb.start(d, 'soak')
        START = time.monotonic()
        prev = None
        last_sample = 0.0
        last_priv = -999.0
        last_settings = -999.0
        last_probe = START
        page_i = 0
        tabs = 0
        counts = {'navigate': 0, 'new_tab': 0, 'close_tab': 0, 'private': 0, 'settings': 0, 'probe': 0}
        lat = []
        active_s = a.active_minutes * 60.0

        def emit(row):
            samples.append(row)
            print('t=%6.1fs pss=%6.1f rss=%6.1f uss=%6.1f procs=%2d fds=%3d cpu=%5.1f%% bowser_pss=%5.1f hist=%s' % (
                row['t_s'], row['pss_mb'], row['rss_mb'], row['uss_mb'], row['procs'], row['fds'], row['cpu_pct'],
                row['bowser']['pss_mb'], row['history_rows']), flush=True)

        while True:
            now = time.monotonic()
            elapsed = now - START
            if elapsed >= a.seconds:
                break
            if prev is None or now - last_sample >= a.sample - 0.5:
                row, prev = sample(marker, prev, last_sample and now - a.sample, history)
                last_sample = now
                emit(row)
            active = elapsed < active_s
            did = False
            if active:
                # one tab action per loop (tabs stay between 1 and 4 site tabs + new-tab page)
                path, t = mb.PAGES[page_i % len(mb.PAGES)]
                page_i += 1
                url = base + path + ('&' if '?' in path else '?') + 'n=%d' % page_i
                if tabs > 0 and page_i % 4 == 0 and tabs >= 2:
                    mb.key(win, 'ctrl+w'); tabs -= 1; counts['close_tab'] += 1; did = True
                    time.sleep(0.5)
                elif page_i % 3 == 0 and tabs < 5:
                    mb.key(win, 'ctrl+t'); time.sleep(0.45)
                    t0 = time.monotonic()
                    mb.goto(win, url)
                    ok = mb.wait_title(win, lambda s, t=t: s.startswith(t), timeout=12)
                    lat.append(round((time.monotonic() - t0) * 1000))
                    tabs += 1; counts['new_tab'] += 1; did = True
                    events.append({'t_s': round(time.monotonic() - START, 1), 'kind': 'new_tab', 'ok': bool(ok), 'ms': lat[-1]})
                elif tabs == 0:
                    t0 = time.monotonic()
                    mb.goto(win, url)
                    ok = mb.wait_title(win, lambda s, t=t: s.startswith(t), timeout=12)
                    lat.append(round((time.monotonic() - t0) * 1000))
                    tabs = 1; counts['navigate'] += 1; did = True
                    events.append({'t_s': round(time.monotonic() - START, 1), 'kind': 'navigate', 'ok': bool(ok), 'ms': lat[-1]})
                else:
                    t0 = time.monotonic()
                    mb.goto(win, url)
                    ok = mb.wait_title(win, lambda s, t=t: s.startswith(t), timeout=12)
                    lat.append(round((time.monotonic() - t0) * 1000))
                    counts['navigate'] += 1; did = True
                    events.append({'t_s': round(time.monotonic() - START, 1), 'kind': 'navigate', 'ok': bool(ok), 'ms': lat[-1]})
                if elapsed - last_priv >= 180:
                    last_priv = elapsed
                    before = set(mb.our_windows(d))
                    mb.key(win, 'ctrl+shift+n')
                    pw = ''
                    end = time.monotonic() + 8
                    while time.monotonic() < end and not pw:
                        for w in mb.our_windows(d):
                            if w not in before:
                                pw = w
                                break
                        time.sleep(0.15)
                    how = 'shortcut'
                    if not pw:
                        how = 'launch'
                        pp = mb.launch(d, 'private', ('--private',))
                        pw = mb.find_window(pp.pid, time.monotonic() + 15)
                    ok = False
                    if pw:
                        time.sleep(0.6)
                        t0 = time.monotonic()
                        mb.goto(pw, base + '/target.html?priv=%d' % int(elapsed))
                        ok = mb.wait_title(pw, lambda s: s.startswith(mb.PAGES[0][1]), timeout=12)
                        closed_ms = round((time.monotonic() - t0) * 1000)
                        time.sleep(0.8)
                        mb.xdo('windowclose', pw)
                        end = time.monotonic() + 6
                        while time.monotonic() < end and pw in mb.our_windows(d):
                            time.sleep(0.15)
                    counts['private'] += 1
                    events.append({'t_s': round(time.monotonic() - START, 1), 'kind': 'private_window', 'via': how,
                                   'ok': bool(ok), 'ms': closed_ms if pw else None,
                                   'closed': bool(pw) and pw not in mb.our_windows(d)})
                if elapsed - last_settings >= 300:
                    last_settings = elapsed
                    mb.key(win, 'ctrl+shift+p'); time.sleep(0.4)
                    mb.type_text('settings'); time.sleep(0.6)
                    mb.xdo('key', '--clearmodifiers', 'Return'); time.sleep(2.5)
                    st = mb.title(win)
                    ok = 'settings' in st.lower()
                    mb.key(win, 'ctrl+w'); time.sleep(1.0)
                    counts['settings'] += 1
                    events.append({'t_s': round(time.monotonic() - START, 1), 'kind': 'settings_tab', 'ok': bool(ok), 'title': st})
                time.sleep(0.6)
            else:
                # idle phase: one responsiveness probe every two minutes
                if now - last_probe >= 120:
                    last_probe = now
                    t0 = time.monotonic()
                    mb.goto(win, base + '/target.html?probe=%d' % counts['probe'])
                    ok = mb.wait_title(win, lambda s: s.startswith(mb.PAGES[0][1]), timeout=12)
                    ms = round((time.monotonic() - t0) * 1000)
                    lat.append(ms); counts['probe'] += 1
                    events.append({'t_s': round(time.monotonic() - START, 1), 'kind': 'probe', 'ok': bool(ok), 'ms': ms})
                time.sleep(1.0)
        # final sample, then a normal close
        row, prev = sample(marker, prev, a.sample, history)
        row['phase'] = 'end_of_soak'
        emit(row)
        t_close = time.monotonic()
        mb.xdo('windowclose', win)
        end = time.monotonic() + 15
        while time.monotonic() < end and mb.own_pids(marker):
            time.sleep(0.2)
        time.sleep(1.0)
        left = mb.own_pids(marker)
        close_info = {'leftover_pids': left, 'close_seconds': round(time.monotonic() - t_close, 1),
                      'session_json_bytes': (db.parent / 'session.json').stat().st_size if (db.parent / 'session.json').exists() else 0,
                      'history_rows_after_close': history()}
        # one more sample of whatever is left (should be nothing)
        final_row, _ = sample(marker, prev, a.sample, history)
        final_row['phase'] = 'after_close'
        emit(final_row)
    finally:
        try: srv.terminate()
        except Exception:
            pass
        try: mb.kill_profile(d)
        except Exception:
            pass

    # summary
    def series(key, rows):
        return [r[key] for r in rows]
    active_rows = [r for r in samples if r['t_s'] <= a.active_minutes * 60]
    idle_rows = [r for r in samples if r['t_s'] > a.active_minutes * 60 and 'phase' not in r]
    def stat(rows, key):
        v = [r[key] for r in rows]
        return {'first': v[0] if v else None, 'last': v[-1] if v else None, 'min': min(v) if v else None,
                'max': max(v) if v else None, 'median': round(statistics.median(v), 1) if v else None} if v else None
    ok_events = [e for e in events if e.get('ok')]
    lat_ok = [e['ms'] for e in events if e.get('ok') and e.get('ms') is not None]
    out = {
        'binary': mb.binary_label(a.binary), 'binary_sha256_note': 'hash target/release/bowser separately',
        'date_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
        'display': a.display, 'requested_seconds': a.seconds, 'active_minutes': a.active_minutes, 'sample_seconds': a.sample,
        'counts': counts, 'events_total': len(events), 'events_ok': len(ok_events),
        'action_latency_ms': {'n': len(lat_ok), 'min': min(lat_ok) if lat_ok else None,
                              'median': round(statistics.median(lat_ok), 1) if lat_ok else None, 'max': max(lat_ok) if lat_ok else None},
        'summary': {'all': {'pss_mb': stat(samples, 'pss_mb'), 'rss_mb': stat(samples, 'rss_mb'), 'uss_mb': stat(samples, 'uss_mb'),
                            'fds': stat(samples, 'fds'), 'cpu_pct': stat(samples, 'cpu_pct'), 'procs': stat(samples, 'procs')},
                    'active_phase': {'pss_mb': stat(active_rows, 'pss_mb'), 'fds': stat(active_rows, 'fds'), 'cpu_pct': stat(active_rows, 'cpu_pct')},
                    'idle_phase': {'pss_mb': stat(idle_rows, 'pss_mb'), 'fds': stat(idle_rows, 'fds'), 'cpu_pct': stat(idle_rows, 'cpu_pct')}},
        'close': close_info, 'events': events, 'samples': samples,
    }
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    Path(a.out).write_text(json.dumps(out, indent=1))
    print('\nSUMMARY', json.dumps({k: out[k] for k in ('counts', 'events_total', 'events_ok', 'action_latency_ms', 'summary', 'close')}, indent=1))
    print('wrote', a.out)


if __name__ == '__main__':
    main()
