# Installing, removing and your data

This page covers the pre-built alpha packages for Linux x86_64: the Debian
package for Linux Mint, Ubuntu and Debian, and the portable archive. It also
lists where Altrum keeps your data and how to delete it yourself.

> **What was actually tested for 0.1.0-alpha.1 (Phase 5.1).** The Debian
> package was installed with `apt-get install` into isolated root
> filesystems of **Linux Mint 22.3** and **Debian 13 (trixie)**, launched
> from `/usr/bin/bowser`, and used to load a local fixture page. On Mint the
> same root filesystem was also used to remove the package, reinstall it,
> upgrade it to a test build numbered `0.1.0~alpha.2`, and confirm that apt
> refuses to move back to `0.1.0~alpha.1` without an explicit downgrade.
> **Ubuntu 24.04 is not verified end to end**: the unprivileged test
> container cannot finish Ubuntu's own base-package post-install scripts
> (details under "Install results" below). A desktop-menu click, a Wayland
> session, a HiDPI display and an installed-package audio/video playback
> test were not exercised. See [INSTALL results](#install-results-phase-51)
> below and [PLATFORMS.md](PLATFORMS.md).

## Upgrading from Bowser

The executable and package are now named `altrum`. Close the old browser
before switching. A new installation uses `~/.config/altrum` and
`~/.local/share/altrum` by default. If only a Bowser profile exists,
Altrum continues to use its `bowser` directories and `bowser.db` in place,
including the original permissions, WebKit storage and session locks.
When both profiles exist, Altrum selects its own and leaves Bowser alone.
The same rules apply with custom XDG directories. Check `browser://about`
for your active config and database paths before removing any data.
Historical setup and test results below refer to the old packages.

## Requirements

- Linux x86_64 with glibc 2.39 or newer.
- GTK 3.24, WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`), JavaScriptCoreGTK 4.1,
  libsoup 3. The engine is **not** bundled: it is the one installed on your
  system and receives security updates from your distribution.
- A working X11 (or Wayland, untested) desktop session.
- No Rust toolchain is needed to install a package.

Linux Mint 22.x, Ubuntu 24.04 LTS and later, and Debian 13 (trixie) ship
these library versions. Debian 12 and Ubuntu 22.04 ship only WebKitGTK 4.0
and are not supported.

## Option 1: Debian package

```sh
cd /path/to/download
sha256sum -c SHA256SUMS --ignore-missing     # checks the .deb against the published checksum
sudo apt install ./altrum_0.1.0~alpha.1_amd64.deb
```

`apt install ./file.deb` (not `dpkg -i`) resolves the library
dependencies from your configured repositories. If apt reports a missing
dependency, install the WebKitGTK 4.1 and GTK 3 packages listed above first.

What the package puts on the system:

| Path | Contents |
| --- | --- |
| `/usr/bin/altrum` | the browser binary (stripped, about 4.8 MB) |
| `/usr/share/applications/altrum.desktop` | desktop launcher: "Altrum Browser", category Network / Web Browser |
| `/usr/share/icons/hicolor/{64,128,256}x{64,128,256}/apps/altrum.png` | the application icon |
| `/usr/share/doc/altrum/PRIVACY-POLICY.md` | user-facing privacy policy |
| `/usr/share/doc/altrum/MANUAL.md` | full reference manual |
| `/usr/share/doc/altrum/copyright` | Debian copyright file; **states the licence is unresolved** |
| `/usr/share/doc/altrum/changelog.Debian.gz` | changelog |

The package contains no maintainer scripts: it does not run anything on
install or removal and does not touch any user's home directory.

Start Altrum from your application menu ("Altrum Browser") or by running
`altrum` in a terminal. Altrum does not accept URLs on the command line;
`altrum --private` opens a private window instead.

## Option 2: Portable archive

The archive is a portable **layout**, not a self-contained bundle: it holds
the browser binary, desktop entry, icon, documents and checksums, and uses
the GTK 3, WebKitGTK 4.1 and libsoup 3 libraries installed on the system,
exactly like the Debian package. On a system without those libraries it
will not start; install the "Requirements" above first, or use the Debian
package, which declares them as dependencies.

```sh
cd /path/to/download
sha256sum -c SHA256SUMS --ignore-missing
tar -xzf altrum-0.1.0-alpha.1-linux-x86_64.tar.gz
cd altrum-0.1.0-alpha.1-linux-x86_64
./altrum                      # run it straight from this folder
```

To add it to your user account without root:

```sh
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
install -m755 altrum ~/.local/bin/altrum
install -m644 altrum.desktop ~/.local/share/applications/altrum.desktop
install -m644 altrum.png ~/.local/share/icons/hicolor/256x256/apps/altrum.png
```

Make sure `~/.local/bin` is on your `PATH` (most desktops already add it).
The archive also contains `PRIVACY-POLICY.md`, `copyright`, `README.txt`
and `SHA256SUMS` for the files inside the archive.

## Verifying a download

Each release publishes:

- `altrum_0.1.0~alpha.1_amd64.deb` and `altrum-0.1.0-alpha.1-linux-x86_64.tar.gz`
- `SHA256SUMS` — SHA-256 of both files, checkable with
  `sha256sum -c SHA256SUMS`
- `build-metadata.txt` — version, target, Rust and library versions used at
  build time, the binary's SHA-256 and size, the `Cargo.lock` hash, and a
  hash of the source tree (`src tests tools packaging docs`)

The packages are not cryptographically signed; there is no release key yet.
Checksums protect against a damaged download and let two people compare the
artifact they have; they only prove origin if you got them through a channel
you trust. The build is reproducible when built from the same source tree
with the same tools: the packaging script uses a fixed timestamp
(`SOURCE_DATE_EPOCH`, by default the modification time of `Cargo.toml`)
and sorted archive contents.

## Install results (Phase 5.1)

The package was tested by installing it with `apt-get install` into isolated
root filesystems extracted from each distribution's own image, as an
unprivileged user inside a bubblewrap sandbox (no root on the test machine,
no writes outside the extracted root filesystems). Each fresh root filesystem
got a throw-away home directory; the host's real browser profiles were never
used.

| Distribution | Result | Evidence |
| --- | --- | --- |
| Linux Mint 22.3 (Zena), x86_64 | **Installed and exercised** | `apt-get install ./bowser_0.1.0~alpha.1_amd64.deb` fetched the dependencies, unpacked, ran `Setting up bowser (0.1.0~alpha.1)` and finished with exit 0. `dpkg-query` reports `install ok installed`. `/usr/bin/bowser` is executable (root:root 0755), `ldd` reports no missing libraries, `desktop-file-validate` accepts the desktop entry, the icon is in `/usr/share/icons/hicolor/256x256/apps/`. Running `/usr/bin/bowser` opened a window, rendered the new-tab page and loaded a local HTTP fixture page; first run created `~/.config/bowser` (0700) with `config.toml` (0600) and `~/.local/share/bowser` (0700) with `bowser.db` (0600). Runtime libraries: `libwebkit2gtk-4.1-0 2.50.3-0ubuntu0.24.04.1`, `libgtk-3-0t64 3.24.41-4ubuntu1.3`, `libsoup-3.0-0 3.4.4-5ubuntu0.6`, `libc6 2.39-0ubuntu8.6`. |
| Debian 13 (trixie), x86_64 | **Installed and exercised** | Same install command and checks, exit 0, `Setting up bowser (0.1.0~alpha.1)`. Launched from `/usr/bin/bowser`, rendered the fixture page, created owner-only profile files. Runtime libraries: `libwebkit2gtk-4.1-0 2.54.5-1~deb13u1`, `libgtk-3-0t64 3.24.49-3`, `libsoup-3.0-0 3.6.5-3`, `libc6 2.41-12+deb13u6`. `desktop-file-validate` is not installed in that root filesystem; the same entry was validated on Mint and on the host. |
| Ubuntu 24.04 LTS (noble), x86_64 | **BLOCKED by the test environment** | The package and all dependencies downloaded and unpacked, but Ubuntu's own base-package post-install scripts fail inside the unprivileged user namespace used for testing: `fontconfig-config`: `chown: changing ownership of '/usr/local/share/fonts': Invalid argument`; `dbus`: `dpkg-statoverride: error: error setting ownership of '/usr/lib/dbus-1.0/dbus-daemon-launch-helper': Invalid argument`; `dbus-daemon`: `fchownat() of /run/dbus/containers failed: Invalid argument`. That chain leaves `libwebkit2gtk-4.1-0` and therefore `bowser` unconfigured (`dpkg: dependency problems prevent configuration of bowser`). This is a limitation of the test container, not an error reported by Bowser's package. A plain Ubuntu 24.04 desktop or VM was not available. |

Follow-up lifecycle checks on the Mint root filesystem (the same package
already installed):

| Step | Result |
| --- | --- |
| `apt-get remove -y bowser` | Exit 0; `/usr/bin/bowser` and package files removed; `~/.config/bowser/config.toml`, `bowser.db` and the rest of the profile were left untouched. |
| Reinstall `bowser_0.1.0~alpha.1_amd64.deb` | Exit 0, state `install ok installed 0.1.0~alpha.1`; existing profile and its modified setting still present. |
| Upgrade to a test package numbered `0.1.0~alpha.2` (same payload, version bumped in the control file only) with `apt-get install ./bowser_0.1.0~alpha.2_amd64.deb` | Exit 0; apt logged `Unpacking bowser (0.1.0~alpha.2) over (0.1.0~alpha.1) ...` and `Setting up bowser (0.1.0~alpha.2)`. The relaunched window restored the previous session tab and the modified artwork setting, proving user data survived the upgrade. |
| `apt-get install -y ./bowser_0.1.0~alpha.1_amd64.deb` (older) after the upgrade | Refused with exit 100: `The following packages will be DOWNGRADED: bowser` / `E: Packages were downgraded and -y was used without --allow-downgrades.` The installed version stayed at `0.1.0~alpha.2`. This confirms in real apt that `0.1.0~alpha.1` sorts below `0.1.0~alpha.2`. |

The install, remove, reinstall, upgrade and refused-downgrade steps above
were carried out with the candidate package built at 20:26 UTC (binary
sha256 `f79fd2bc…`, 5,009,768 bytes). After the final candidate binary was
frozen (`b4f467db…`, 5,009,896 bytes; the difference is the last phase of
code edits before the freeze), the **final** package
(`bowser_0.1.0~alpha.1_amd64.deb`, sha256 `eee85aba…`, binary inside
sha256 `b4f467db…`) was installed over it in both root filesystems:

- **Debian 13:** `apt-get install --reinstall ./bowser_final.deb` exited 0
  (`Setting up bowser (0.1.0~alpha.1)`), `dpkg-query` reported
  `install ok installed | 0.1.0~alpha.1 | 5084 KB`, the installed
  `/usr/bin/bowser` has sha256 `b4f467db…`, `ldd` shows no missing
  libraries.
- **Linux Mint 22.3:** the root filesystem was on the test `0.1.0~alpha.2`
  package from the upgrade step, so plain `apt-get install --reinstall` was
  refused as a downgrade (exit 100, `E: Packages were downgraded and -y was
  used without --allow-downgrades.`). With
  `--allow-downgrades --reinstall` it exited 0, apt logged
  `Unpacking bowser (0.1.0~alpha.1) over (0.1.0~alpha.2)`, `dpkg-query`
  reported `install ok installed | 0.1.0~alpha.1 | 5084 KB`, and the
  installed binary is `b4f467db…`; `desktop-file-validate` accepts the
  installed entry, the 256×256 icon is installed, `ldd` shows no missing
  libraries.

Both installed final packages were then launched and each loaded
`http://127.0.0.1:8097/` (a local two-paragraph fixture with a script); the
window title became `Final package fixture — bowser` and the script's
timestamp was rendered. Screenshots (scratch, not committed):
`/tmp/opencode/ui51-shots/final-mint-installed.png` and
`final-debian-installed.png`. Final package checksums are in `dist/SHA256SUMS`
and in [VERIFICATION-HISTORY.md](VERIFICATION-HISTORY.md).

Not exercised on an installed package: launching from a desktop menu click
(the desktop entry was validated, and the binary was launched directly from
`/usr/bin/bowser`), Wayland sessions, HiDPI/fractional scaling, audio/video
playback, printing, file chooser dialogs and the portable archive's
`~/.local` install commands. Those are listed as NOT TESTED in the
verification record.

## Removing Altrum

```sh
sudo apt remove altrum        # remove the program
sudo apt purge altrum         # remove the program and its system-wide files
```

or, for the portable install, delete the files you copied:

```sh
rm -f ~/.local/bin/altrum ~/.local/share/applications/altrum.desktop \
      ~/.local/share/icons/hicolor/256x256/apps/altrum.png
```

**Removing Altrum does not delete your browsing data.** This is deliberate:
uninstalling or upgrading a program should not silently erase history,
bookmarks, settings, cookies or downloaded files. Nothing in the package or
in Altrum itself removes your profile when the program is removed.

## Where your data lives, and how to delete it

Altrum follows the XDG base-directory variables, falling back to the
standard `~/.config`, `~/.local/share` and `~/.cache`.

| Directory | Contents |
| --- | --- |
| `~/.config/altrum/` | `config.toml` (settings, permission block-lists, keybindings, privacy preset) |
| `~/.local/share/altrum/` | `altrum.db` (history, bookmarks, download history, stored site permissions), `session.json`, `diagnostics/`, `exports/`, and `webkit/` (cookies, local storage, IndexedDB, service workers, compiled content-blocker cache) |
| `~/.cache/altrum/` | WebKitGTK's HTTP cache |
| `~/Downloads/` (or your configured download folder) | files you downloaded; Altrum never deletes these |
| `~/Desktop/`, `~/Documents/` etc. | files you saved or exported yourself |

For a new Altrum profile only, confirm the paths in `browser://about`, quit every window and then
delete those directories yourself:

```sh
rm -rf ~/.config/altrum ~/.local/share/altrum ~/.cache/altrum
```

Downloaded files are ordinary files in your download folder and are **not**
covered by that command; delete them separately if you want them gone. The
Settings → Data management page can also clear individual categories
(history, cookies, cache, site storage, stored permissions, download history,
diagnostics) without deleting the whole profile. A private window stores
nothing when it closes and uses a temporary profile separate from the normal
one.

## Building from source

```sh
# Debian / Ubuntu / Linux Mint development packages
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev \
     libjavascriptcoregtk-4.1-dev libsoup-3.0-dev rustup
rustup toolchain install 1.100.1     # rust-toolchain.toml pins the tested compiler; MSRV is 1.92
tools/build-release.sh
./target/release/altrum
```

To rebuild the packages from a built binary (needs `dpkg-deb`, `fakeroot`
not required, `tar`, `gzip`, `sha256sum`):

```sh
tools/build-package.sh               # writes dist/altrum_*.deb, the tarball, SHA256SUMS, build-metadata.txt
```

The interface JavaScript and CSS are embedded in the binary at compile time;
`run.sh` rebuilds when they change.
