# Linux platform support

> Historical record from before the rename to **Altrum Browser**. The original
> Bowser names, paths and measurements identify the builds that were tested.

This page separates what has actually been run from what is expected to work
and what is unsupported. Bowser 0.1.0-alpha.1 was built on one machine
(Debian testing, Xephyr nested X, no audio device) and verified there. In
Phase 5.1 the built Debian package was also installed with `apt-get` inside
isolated Linux Mint 22.3 and Debian 13 root filesystems and launched from
`/usr/bin/bowser`. Nothing here was tested on a real Ubuntu 24.04 desktop, a
Wayland session, HiDPI or fractional scaling, audio hardware, a screen reader
or under a window manager.

## Tested

| Item | Value |
| --- | --- |
| Distribution | Debian testing/unstable, x86_64, glibc 2.41, kernel 6.12 |
| Web engine | WebKitGTK 4.1, `libwebkit2gtk-4.1-0` 2.54.5 |
| Toolkit | GTK 3.24.49 (`libgtk-3-0t64`), libsoup 3.6.5, JavaScriptCoreGTK 4.1 |
| Display | X11 through a nested **Xephyr** server, 1400×1000, **no window manager** |
| Scale | 1×, one screen, no GPU acceleration (software rendering) |
| Toolchain | rustc/cargo 1.100.1 (MSRV declared 1.92) |
| Audio | none (no sound device was exercised) |

Everything in the automated suite (`tests/e2e/run.sh`) and the memory and
artwork benchmarks ran in that environment. Where a test needed a display it
used the nested Xephyr server; no test touched the host's desktop session.

### Tested with the installed package (Phase 5.1)

Each distribution root filesystem was extracted from the distribution's own
image and run as an unprivileged user inside `bubblewrap` (no root on the
test machine, throw-away home directory inside the root filesystem).

| Item | Linux Mint 22.3 (Zena) | Debian 13 (trixie) |
| --- | --- | --- |
| Install | `apt-get install ./bowser_0.1.0~alpha.1_amd64.deb`, exit 0, `dpkg-query`: `install ok installed` | same command, exit 0, `install ok installed` |
| Web engine | `libwebkit2gtk-4.1-0` 2.50.3-0ubuntu0.24.04.1 | `libwebkit2gtk-4.1-0` 2.54.5-1~deb13u1 |
| Toolkit / libsoup | GTK 3.24.41, libsoup 3.4.4 | GTK 3.24.49-3, libsoup 3.6.5-3, libc6 2.41 |
| Launch | `/usr/bin/bowser` on Xephyr, no window manager; window opened, local fixture page rendered, profile files owner-only | same |
| Lifecycle | remove → reinstall → upgrade to a test `0.1.0~alpha.2` → downgrade refused; settings and session survived | install only |

Details and exact messages: [INSTALL.md](INSTALL.md#install-results-phase-51).
No public site was loaded from inside either root filesystem and no desktop
menu click was exercised (the `.desktop` entry was validated on Mint and on
the host).

## Expected to work

- **Linux Mint 22.x, Ubuntu 24.04 LTS and later, Debian 13 (trixie)** on
  x86_64. These ship glibc 2.39 or newer, GTK 3.24 and WebKitGTK 4.1
  (`libwebkit2gtk-4.1-0`), which is what the Debian package depends on.
  Mint 22.3 and Debian 13 were installed and launched in isolated root
  filesystems as described above. **Ubuntu 24.04 was not**: the package and
  dependencies downloaded and unpacked, but Ubuntu's own base-package
  post-install scripts (`fontconfig-config`, `dbus`, `dbus-daemon`) fail
  inside the unprivileged test container (ownership changes return
  `Invalid argument`), leaving `libwebkit2gtk-4.1-0` and `bowser`
  unconfigured. That is a limitation of the test setup; a real Ubuntu 24.04
  desktop run is still required. Linux Mint 21.x, LMDE and newer Ubuntu
  releases were not tried.
- **X11 desktops and window managers** in general: Bowser is an ordinary GTK
  3 application. Tested without a window manager (under Xephyr); behaviour
  under Cinnamon, GNOME, KDE, Xfce or tiling window managers has not been
  checked, including minimise/maximise shortcuts, focus handling and how the
  window is decorated.

## Not verified

These may work, but there is no evidence either way:

- **Wayland** (native Wayland session, including XWayland and fractional
  scaling). Tao/Wry support Wayland through GTK, but no Wayland session was
  available.
- **HiDPI scaling** (GTK `GDK_SCALE=2`, X11 DPI settings, fractional scale)
  and **multi-monitor** setups.
- **Desktop integration**: launching from a menu, the `.desktop` entry
  (`desktop-file-validate` passes on the host and on the Mint root
  filesystem; a menu click was not tested), icon themes, opening
  links from other applications (Bowser does not accept URLs on the command
  line), default-browser registration (not offered).
- **Audio and video playback** (HTML5 `<audio>`/`<video>`, DRM), the print
  dialog and real printers, clipboard integration with other applications
  beyond the in-browser clipboard permission.
- **Input methods** (IBus, fcitx, CJK composition), text-to-speech and
  **screen readers** (AT-SPI), touchscreens, pen input, gamepads.
- **GPU / hardware acceleration** paths, NVIDIA proprietary drivers, hybrid
  graphics, and WebKitGTK's DMA-BUF renderer (WebKitGTK picks its renderer;
  Bowser does not override it).
- **arm64 / other architectures**: the packages are x86_64 only.

## Unsupported

- **Distributions without WebKitGTK 4.1**: Debian 12 (bookworm) and Ubuntu
  22.04 and older ship only the 4.0 API. Bowser is built against 4.1
  (`webkit2gtk-4.1`); build from source is not supported against 4.0 either.
- **Bundling the engine**: Bowser never ships its own WebKitGTK. Engine
  security updates come from the distribution, so a system whose WebKitGTK is
  unmaintained is not a supported target.
- **Flatpak, Snap, AppImage**: none is produced.
- **Non-Linux systems**: the interface layer (`tao`/`wry`/`webkit2gtk`)
  targets Linux with GTK 3 only.

## Checking your own system

```sh
pkg-config --modversion webkit2gtk-4.1 gtk+-3.0     # 2.54.5 / 3.24.49 on the tested machine
ldd "$(command -v bowser)" | grep -E 'webkit2gtk-4.1|gtk-3|javascriptcoregtk-4.1|soup-3.0|not found'
getconf GNU_LIBC_VERSION                            # 2.39 or newer for the Debian package
echo "$XDG_SESSION_TYPE"                            # "x11" is the tested session type
```

If a library line says "not found", the package dependencies were not
installed (use `apt install ./` so apt resolves them).

## Reporting a platform result

There is no issue tracker yet. If the owner publishes the repository, results
for Mint, Ubuntu, Wayland or HiDPI sessions are the most useful additions to
this page; include the command outputs above, the Bowser version from the
About page, and what you did.
