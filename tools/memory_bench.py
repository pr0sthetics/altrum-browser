#!/usr/bin/env python3
"""Memory benchmark for Bowser (release binary) on a nested X display.

Measures total and per-process-group memory of Bowser and the WebKitGTK
helper processes it spawns, on local fixture pages served by
tests/e2e/server.py. Nothing contacts the internet.

Per process (from /proc/<pid>/smaps_rollup and /proc/<pid>/status):
  Rss   resident set size
  Pss   proportional set size (shared pages split between sharers)
  Uss   Private_Clean + Private_Dirty (memory only this process holds)
  Swap  swapped-out pages
  HWM   VmHWM peak resident set (high-water mark since the process started)
Pss is the number to compare across scenarios: summing Rss double-counts
shared pages that WebKit maps into several helpers.

Process groups (from /proc/<pid>/cmdline):
  bowser   the Bowser UI process
  web      WebKitWebProcess helpers (one or more)
  net      WebKitNetworkProcess
  gpu      WebKitGPUProcess
  other    bwrap sandbox wrappers and anything else in the profile's tree
Processes are attributed to this run by their environment (the profile
directory is in XDG_CONFIG_HOME / XDG_DATA_HOME), so an unrelated Bowser
instance is never counted or killed.

Usage:
  tools/memory_bench.py [--binary PATH] [--display :97] [--xdotool PATH]
                        [--out artifacts/phase5-memory.json] [--quick]
                        [--soak-seconds N] [--no-soak]
"""
import argparse, glob, json, os, shutil, signal, statistics, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def binary_label(binary):
    """Keep build-machine account and directory names out of shared reports."""
    path = Path(binary).resolve()
    if path == ROOT / 'target/release/bowser':
        return 'target/release/bowser'
    return path.name


# Only fixtures that never raise a permission prompt belong here: a prompt
# takes keyboard focus, so later Ctrl+W / Ctrl+T / Ctrl+Shift+N presses would be
# swallowed by the prompt and the remaining scenarios would silently measure
# the same window. The permission fixtures were used in the first Phase 5
# run and that is exactly what happened; see docs/PERFORMANCE.md section 8.
PAGES = [
    ('/target.html', 'Bowser Redirect Target'),
    ('/find.html', 'Bowser Find Fixture'),
    ('/search?q=alpha', 'Bowser Search Fixture'),
    ('/cookie.html?tag=a', 'Bowser Cookie Fixture'),
    ('/opened?n=1', 'Bowser Opened 1'),
    ('/opened?n=2', 'Bowser Opened 2'),
    ('/opened?n=3', 'Bowser Opened 3'),
    ('/opened?n=4', 'Bowser Opened 4'),
    ('/iframe-child.html', 'Bowser Iframe Child'),
    ('/trust', 'Bowser Trust Probe'),
]
GROUPS = ['bowser', 'web', 'net', 'gpu', 'other']


def parse_args():
    ap = argparse.ArgumentParser()
    ap.add_argument('--binary', default=os.environ.get('BOWSER_BIN') or str(ROOT / 'target/release/bowser'))
    ap.add_argument('--display', default=os.environ.get('BENCH_DISPLAY', ':97'))
    ap.add_argument('--xdotool', default=os.environ.get('XDOTOOL', '/tmp/opencode/xdo/root/usr/bin/xdotool'))
    ap.add_argument('--xdotool-lib', default=os.environ.get('XDOTOOL_LIB', '/tmp/opencode/xdo/root/usr/lib/x86_64-linux-gnu'))
    ap.add_argument('--out', default=str(ROOT / 'artifacts/phase5-memory.json'))
    ap.add_argument('--work', default='/tmp/opencode/membench')
    ap.add_argument('--quick', action='store_true', help='shorter settle and soak times')
    ap.add_argument('--soak-seconds', type=int, default=0)
    ap.add_argument('--no-soak', action='store_true')
    return ap.parse_args()


ARGS = None
XDO_ENV = None
RESULTS = []
BOW = None


def xdo(*args, timeout=5):
    try:
        r = subprocess.run([ARGS.xdotool] + [str(a) for a in args], env=XDO_ENV, capture_output=True, text=True, timeout=timeout)
        return r.stdout.strip()
    except Exception:
        return ''


def title(win):
    return xdo('getwindowname', win)


def focus(win):
    xdo('windowraise', win); xdo('windowactivate', win); xdo('windowfocus', win)
    xdo('mousemove', '--window', win, 640, 420)
    time.sleep(0.12)


def key(win, *keys):
    focus(win)
    xdo('key', '--clearmodifiers', *keys)
    time.sleep(0.08)


def type_text(text):
    xdo('type', '--clearmodifiers', '--delay', '4', text)


def goto(win, url):
    key(win, 'ctrl+l'); time.sleep(0.12)
    key(win, 'ctrl+a')
    type_text(url); time.sleep(0.1)
    xdo('key', '--clearmodifiers', 'Return')


def wait_title(win, pred, timeout=12.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if pred(title(win)):
            return True
        time.sleep(0.03)
    return False


def own_pids(marker):
    """Pids whose environment contains this run's profile directory."""
    needle = marker.encode()
    out = []
    for envf in glob.glob('/proc/[0-9]*/environ'):
        try:
            pid = int(envf.split('/')[2])
            if pid == os.getpid():
                continue
            if needle in open(envf, 'rb').read():
                out.append(pid)
        except Exception:
            pass
    return out


def group_of(pid):
    try:
        cmd = open('/proc/%d/cmdline' % pid, 'rb').read().split(b'\0')
    except Exception:
        return 'other'
    text = b' '.join(c for c in cmd if c).decode('utf-8', 'replace')
    if 'WebKitWebProcess' in text:
        return 'web'
    if 'WebKitNetworkProcess' in text:
        return 'net'
    if 'WebKitGPUProcess' in text:
        return 'gpu'
    first = cmd[0].decode('utf-8', 'replace') if cmd and cmd[0] else ''
    if os.path.basename(first) == 'bowser' or first == ARGS.binary:
        return 'bowser'
    return 'other'


def proc_mem(pid):
    out = {'rss': 0, 'pss': 0, 'uss': 0, 'swap': 0, 'hwm': 0}
    try:
        for line in open('/proc/%d/smaps_rollup' % pid):
            k, _, rest = line.partition(':')
            v = rest.split()
            if not v:
                continue
            n = int(v[0])
            if k == 'Rss': out['rss'] = n
            elif k == 'Pss': out['pss'] = n
            elif k == 'Swap': out['swap'] = n
            elif k == 'Private_Clean': out['uss'] += n
            elif k == 'Private_Dirty': out['uss'] += n
    except Exception:
        return None
    try:
        for line in open('/proc/%d/status' % pid):
            if line.startswith('VmHWM:'):
                out['hwm'] = int(line.split()[1])
                break
    except Exception:
        pass
    return out


def snapshot(marker):
    """Totals and per-group memory in KiB for every process of this profile."""
    tot = {'rss': 0, 'pss': 0, 'uss': 0, 'swap': 0, 'procs': 0}
    groups = {g: {'rss': 0, 'pss': 0, 'uss': 0, 'swap': 0, 'procs': 0, 'hwm_max': 0} for g in GROUPS}
    for pid in own_pids(marker):
        m = proc_mem(pid)
        if m is None:
            continue
        g = group_of(pid)
        tot['rss'] += m['rss']; tot['pss'] += m['pss']; tot['uss'] += m['uss']; tot['swap'] += m['swap']; tot['procs'] += 1
        gg = groups[g]
        gg['rss'] += m['rss']; gg['pss'] += m['pss']; gg['uss'] += m['uss']; gg['swap'] += m['swap']; gg['procs'] += 1
        gg['hwm_max'] = max(gg['hwm_max'], m['hwm'])
    return tot, groups


def mb(kb):
    return round(kb / 1024.0, 1)


def fmt_snapshot(tot, groups):
    row = {'total': {'rss_mb': mb(tot['rss']), 'pss_mb': mb(tot['pss']), 'uss_mb': mb(tot['uss']),
                     'swap_mb': mb(tot['swap']), 'procs': tot['procs']},
           'groups': {g: {'rss_mb': mb(v['rss']), 'pss_mb': mb(v['pss']), 'uss_mb': mb(v['uss']),
                          'procs': v['procs'], 'hwm_max_mb': mb(v['hwm_max'])} for g, v in groups.items() if v['procs']}}
    return row


def record(name, **kw):
    kw['name'] = name
    RESULTS.append(kw)
    out = Path(ARGS.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({'binary': binary_label(ARGS.binary), 'binary_bytes': os.path.getsize(ARGS.binary), 'date': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()), 'results': RESULTS}, indent=1))
    print(json.dumps(kw), flush=True)


def make_profile(name, config=None):
    d = Path(ARGS.work) / name
    if d.exists():
        shutil.rmtree(d)
    for sub in ('config/bowser', 'data', 'cache', 'home'):
        (d / sub).mkdir(parents=True, exist_ok=True)
    if config is not None:
        (d / 'config/bowser/config.toml').write_text(config)
        os.chmod(d / 'config/bowser/config.toml', 0o600)
    return d


def env_for(d):
    return dict(os.environ, DISPLAY=ARGS.display, XDG_CONFIG_HOME=str(d / 'config'), XDG_DATA_HOME=str(d / 'data'),
                XDG_CACHE_HOME=str(d / 'cache'), HOME=str(d / 'home'), XDG_SESSION_TYPE='x11')


def launch(d, label, args=()):
    log = open(d / ('bowser-%s.log' % label), 'w')
    p = subprocess.Popen([ARGS.binary] + list(args), env=env_for(d), stdout=log, stderr=log, stdin=subprocess.DEVNULL, start_new_session=True)
    return p


def find_window(pid, deadline):
    while time.monotonic() < deadline:
        for w in xdo('search', '--onlyvisible', '--class', '^Bowser$').split():
            if xdo('getwindowpid', w) == str(pid):
                return w
        if not os.path.exists('/proc/%d' % pid):
            return ''
        time.sleep(0.05)
    return ''


def start(d, label, args=()):
    p = launch(d, label, args)
    win = find_window(p.pid, time.monotonic() + 25)
    if not win:
        raise RuntimeError('no window for ' + label)
    return p, win


def kill_profile(d):
    """Terminate only the processes that carry this profile's environment."""
    marker = str(d)
    pids = set(own_pids(marker))
    for pid in pids:
        try: os.kill(pid, signal.SIGTERM)
        except Exception: pass
    end = time.monotonic() + 5
    while time.monotonic() < end and own_pids(marker):
        time.sleep(0.1)
    for pid in own_pids(marker):
        try: os.kill(pid, signal.SIGKILL)
        except Exception: pass
    time.sleep(0.4)


def open_page(win, base, i, settle):
    path, t = PAGES[i % len(PAGES)]
    sep = '&' if '?' in path else '?'
    url = base + path + sep + 'n=%d' % i
    key(win, 'ctrl+t'); time.sleep(0.45)
    goto(win, url)
    ok = wait_title(win, lambda s: s.startswith(t), timeout=12)
    if not ok:
        print('WARN: page did not reach its title:', path, '| window title:', title(win), flush=True)
    time.sleep(settle)
    return ok

def our_windows(d):
    pids = {str(x) for x in own_pids(str(d)) if group_of(x) == 'bowser'}
    return [w for w in xdo('search', '--onlyvisible', '--class', '^Bowser$').split() if xdo('getwindowpid', w) in pids]


def measure(d, label, settle, **extra):
    time.sleep(settle)
    tot, groups = snapshot(str(d))
    snap = fmt_snapshot(tot, groups)
    record(label, **snap, **extra)
    return snap


def main():
    global ARGS, XDO_ENV
    ARGS = parse_args()
    XDO_ENV = dict(os.environ, DISPLAY=ARGS.display, LD_LIBRARY_PATH=ARGS.xdotool_lib)
    if not xdo('getdisplaygeometry'):
        print('display %s is not available (start Xephyr there first)' % ARGS.display, file=sys.stderr)
        sys.exit(2)
    settle = 1.5 if ARGS.quick else 3.0
    soak = ARGS.soak_seconds or (0 if ARGS.no_soak else (30 if ARGS.quick else 120))
    work = Path(ARGS.work); work.mkdir(parents=True, exist_ok=True)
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
    print('fixture', base, 'display', ARGS.display, 'soak', soak, 's', flush=True)
    try:
        # 1-4: empty, one site, 5 tabs, 10 tabs -------------------------
        d = make_profile('session')
        p, win = start(d, 'session')
        measure(d, 'empty_window_new_tab', settle + 1.5)

        key(win, 'ctrl+l'); time.sleep(0.12); key(win, 'ctrl+a'); type_text(base + '/target.html'); xdo('key', '--clearmodifiers', 'Return')
        if not wait_title(win, lambda s: s.startswith(PAGES[0][1]), timeout=12):
            print('WARN: one-site page title not seen:', title(win), flush=True)
        time.sleep(settle)
        key(win, 'ctrl+w'); time.sleep(0.5)   # close the initial new-tab page; one site tab remains
        measure(d, 'one_site_tab', settle)

        opened = 1
        for i in range(1, 5):
            if open_page(win, base, i, settle): opened += 1
        measure(d, 'five_tabs', settle)

        for i in range(5, 10):
            if open_page(win, base, i, settle): opened += 1
        measure(d, 'ten_tabs', settle)
        print('opened site tabs:', opened, flush=True)

        # 5: tab churn — open and close five more pages, then settle back
        for i in range(10, 15):
            path, t = PAGES[i % len(PAGES)]
            sep = '&' if '?' in path else '?'
            key(win, 'ctrl+t'); time.sleep(0.45)
            goto(win, base + path + sep + 'n=%d' % i)
            wait_title(win, lambda s: s.startswith(t), timeout=12)
            time.sleep(0.8)
            key(win, 'ctrl+w'); time.sleep(0.5)
        measure(d, 'after_tab_churn_10_tabs', settle + 1.0)

        # 6: close the site tabs one at a time -> back to one new-tab page.
        # Retry until the process count confirms the site tabs are gone, so a
        # missed key press cannot be mistaken for a closed tab.
        tabs_closed = False
        for _ in range(30):
            tot, groups = snapshot(str(d))
            if groups['web']['procs'] <= 1:
                tabs_closed = True
                break
            key(win, 'ctrl+w'); time.sleep(0.6)
        if not tabs_closed:
            print('WARN: site tabs still open after closing; window title:', title(win), flush=True)
        measure(d, 'back_to_empty_after_closing_tabs', settle + 1.5, tabs_closed=tabs_closed)

        # 7: extended soak with five site tabs and the new-tab page idle
        soak_samples = []
        if soak > 0:
            key(win, 'ctrl+t'); time.sleep(0.5)
            for i in range(5):
                path, t = PAGES[i]
                if i:
                    key(win, 'ctrl+t'); time.sleep(0.45)
                goto(win, base + path)
                wait_title(win, lambda s, t=t: s.startswith(t), timeout=12)
                time.sleep(0.4)
            tot, groups = snapshot(str(d))
            print('soak start: processes', tot['procs'], 'web', groups['web']['procs'], 'net', groups['net']['procs'], flush=True)
            t0 = time.monotonic()
            while True:
                elapsed = time.monotonic() - t0
                tot, groups = snapshot(str(d))
                s = fmt_snapshot(tot, groups)
                soak_samples.append({'t_s': round(elapsed, 1), 'rss_mb': s['total']['rss_mb'], 'pss_mb': s['total']['pss_mb'],
                                     'uss_mb': s['total']['uss_mb'], 'procs': s['total']['procs'],
                                     'web_pss_mb': s['groups'].get('web', {}).get('pss_mb', 0.0)})
                if elapsed >= soak: break
                time.sleep(min(15.0, max(0.5, soak - elapsed)))
            record('soak_5_tabs_seconds', seconds=soak, samples=soak_samples)

        # 8: a second normal window. Bowser has no Ctrl+N: a second normal
        # window is a second bowser process started on the same profile (the
        # multi-instance mode the store and session are designed for).
        before_wins = our_windows(d)
        launch(d, 'second')
        end = time.monotonic() + 15
        while time.monotonic() < end and len(our_windows(d)) <= len(before_wins):
            time.sleep(0.2)
        time.sleep(1.0)
        wins = our_windows(d)
        window_opened = len(wins) > len(before_wins)
        print('windows before second instance:', len(before_wins), 'after:', len(wins), flush=True)
        measure(d, 'second_window_same_profile', settle + 1.0, window_opened=window_opened)
        # close the second window with the palette so the first one stays
        newer = ''
        for w in wins:
            if w != win:
                newer = w
                break
        closed_via = ''
        if newer:
            closed_via = 'palette'
            key(newer, 'ctrl+shift+p'); time.sleep(0.35); type_text('close window'); time.sleep(0.35)
            xdo('key', '--clearmodifiers', 'Return'); time.sleep(1.8)
            if newer in our_windows(d):
                # Palette entry did not close it: terminate only that window's
                # own browser process (SIGTERM), not the profile.
                closed_via = 'sigterm'
                pid = xdo('getwindowpid', newer)
                try: os.kill(int(pid), signal.SIGTERM)
                except Exception: pass
                time.sleep(1.8)
            if newer in our_windows(d):
                print('WARN: second window still open after close attempts', flush=True)
            measure(d, 'after_second_window_closed', settle + 1.0, via=closed_via)

        # 9: a private window (its own Bowser process and separate profile)
        base_bow = [x for x in own_pids(str(d)) if group_of(x) == 'bowser']
        pmethod = 'ctrl+shift+n'
        bowser_procs = base_bow
        for _ in range(2):
            key(win, 'ctrl+shift+n'); time.sleep(3.0)
            bowser_procs = [x for x in own_pids(str(d)) if group_of(x) == 'bowser']
            if len(bowser_procs) > len(base_bow):
                break
        if len(bowser_procs) <= len(base_bow):
            # Shortcut did not register: open a private window directly
            # (bowser --private), which is what the shortcut spawns.
            pmethod = 'launch'
            launch(d, 'private', ('--private',))
            end = time.monotonic() + 15
            while time.monotonic() < end:
                bowser_procs = [x for x in own_pids(str(d)) if group_of(x) == 'bowser']
                if len(bowser_procs) > len(base_bow):
                    break
                time.sleep(0.2)
            time.sleep(1.0)
            bowser_procs = [x for x in own_pids(str(d)) if group_of(x) == 'bowser']
        private_opened = len(bowser_procs) > len(base_bow)
        print('windows with private window open:', len(our_windows(d)), 'bowser processes:', len(bowser_procs), 'method:', pmethod, flush=True)
        measure(d, 'with_private_window_open', settle + 1.0, via=pmethod, private_opened=private_opened)

        kill_profile(d)
        time.sleep(0.5)
        left = own_pids(str(d))
        record('cleanup', remaining_processes=len(left))

        # 10: standalone private window only, fresh launch with --private
        d2 = make_profile('private')
        p2, w2 = start(d2, 'private', ('--private',))
        measure(d2, 'private_window_only_empty', settle + 1.5)
        goto(w2, base + '/target.html')
        wait_title(w2, lambda s: s.startswith(PAGES[0][1]), timeout=12)
        measure(d2, 'private_window_one_site', settle)
        kill_profile(d2)
        record('cleanup_private', remaining_processes=len(own_pids(str(d2))))
    finally:
        try: srv.terminate()
        except Exception: pass
        for name in ('session', 'private'):
            try: kill_profile(Path(ARGS.work) / name)
            except Exception: pass

    # Markdown summary on stdout
    print('\n| Scenario | Procs | RSS MB | PSS MB | USS MB | bowser PSS | web PSS | net PSS |')
    print('| --- | --- | --- | --- | --- | --- | --- | --- |')
    for r in RESULTS:
        if 'total' not in r:
            continue
        g = r['groups']
        print('| %s | %d | %.1f | %.1f | %.1f | %.1f | %.1f | %.1f |' % (
            r['name'], r['total']['procs'], r['total']['rss_mb'], r['total']['pss_mb'], r['total']['uss_mb'],
            g.get('bowser', {}).get('pss_mb', 0.0), g.get('web', {}).get('pss_mb', 0.0), g.get('net', {}).get('pss_mb', 0.0)))


if __name__ == '__main__':
    main()
