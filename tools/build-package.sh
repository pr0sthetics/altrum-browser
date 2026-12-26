#!/usr/bin/env bash
# Build the distributable artifacts for one Altrum release:
#   dist/altrum_<version>_amd64.deb
#   dist/altrum-<version>-linux-x86_64.tar.gz
#   dist/SHA256SUMS
#   dist/build-metadata.txt
#
# Inputs: target/release/altrum (build it first with
#   tools/build-release.sh), packaging/, docs/.
# Nothing here needs root: the Debian package is assembled in a temporary
# directory and archived with dpkg-deb --root-owner-group, so it is never
# installed by this script.
#
# Environment:
#   ALTRUM_BIN          binary to package (default target/release/altrum)
#   DIST                output directory (default <repo>/dist)
#   SOURCE_DATE_EPOCH   timestamp used inside the archives (default: the
#                       modification time of Cargo.toml, so repeated builds
#                       from unchanged sources get the same timestamps)
set -euo pipefail
umask 022

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
[ -n "$VERSION" ] || { echo "could not read version from Cargo.toml" >&2; exit 1; }
# Debian ordering: 0.1.0-alpha.1 becomes 0.1.0~alpha.1 so that the
# pre-release sorts BEFORE 0.1.0 (see tools/debian-version.sh).
# shellcheck source=tools/debian-version.sh
. "$ROOT/tools/debian-version.sh"
DEB_VERSION="$(altrum_debian_version "$VERSION")" || {
    echo "application version '$VERSION' cannot be converted to a Debian version" >&2
    exit 1
}
if command -v dpkg >/dev/null 2>&1; then
    # A converted pre-release must sort below its own final release; a stable
    # version converts to itself. Guard against a converter regression.
    base="${VERSION%%-*}"
    if [ "$DEB_VERSION" != "$base" ] && ! dpkg --compare-versions "$DEB_VERSION" lt "$base"; then
        echo "Debian version $DEB_VERSION does not sort below $base" >&2
        exit 1
    fi
fi
ARCH=amd64
BIN="${ALTRUM_BIN:-$ROOT/target/release/altrum}"
DIST="${DIST:-$ROOT/dist}"
[ -x "$BIN" ] || { echo "missing $BIN; run: tools/build-release.sh" >&2; exit 1; }
# Refuse to distribute binaries that expose a build account through source paths.
if LC_ALL=C grep -aEq '/(home|Users)/[^/[:space:]]+/[.]cargo/|/(home|Users)/[^/[:space:]]+/[^[:space:]]*/src/[^[:space:]]*[.]rs' "$BIN"; then
    echo "Build-machine paths found in binary. Rebuild with tools/build-release.sh." >&2
    exit 1
fi
for f in packaging/altrum.desktop packaging/copyright packaging/icons/altrum-64.png \
         packaging/icons/altrum-128.png packaging/icons/altrum-256.png docs/PRIVACY-POLICY.md; do
    [ -f "$f" ] || { echo "missing packaging input: $f" >&2; exit 1; }
done

SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(stat -c %Y Cargo.toml)}"
export SOURCE_DATE_EPOCH

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/altrum-pkg.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$DIST"

# ---------------------------------------------------------------- Debian ---
DEBROOT="$STAGE/deb"
install -Dm755 "$BIN" "$DEBROOT/usr/bin/altrum"
install -Dm644 packaging/altrum.desktop "$DEBROOT/usr/share/applications/altrum.desktop"
for size in 64 128 256; do
    install -Dm644 "packaging/icons/altrum-${size}.png" "$DEBROOT/usr/share/icons/hicolor/${size}x${size}/apps/altrum.png"
done
install -Dm644 docs/PRIVACY-POLICY.md "$DEBROOT/usr/share/doc/altrum/PRIVACY-POLICY.md"
install -Dm644 docs/MANUAL.md "$DEBROOT/usr/share/doc/altrum/MANUAL.md"
install -Dm644 packaging/copyright "$DEBROOT/usr/share/doc/altrum/copyright"
gzip -9n -c CHANGELOG.md > "$STAGE/changelog.Debian.gz"
install -Dm644 "$STAGE/changelog.Debian.gz" "$DEBROOT/usr/share/doc/altrum/changelog.Debian.gz"
mkdir -p "$DEBROOT/DEBIAN"
# Runtime requirements: the system WebKitGTK 4.1 / GTK 3 stack, never bundled.
DEB_DEPENDS="libc6 (>= 2.39), libgcc-s1, libglib2.0-0t64 | libglib2.0-0, libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0, libdbus-1-3"
DEB_RECOMMENDS="xdg-utils"
cat > "$DEBROOT/DEBIAN/control" <<EOF
Package: altrum
Version: $DEB_VERSION
Section: web
Priority: optional
Architecture: $ARCH
Depends: $DEB_DEPENDS
Recommends: $DEB_RECOMMENDS
Installed-Size: $(du -sk "$DEBROOT/usr" | cut -f1)
Maintainer: Altrum project (no published maintainer address yet) <maintainer@altrum.invalid>
Description: terminal-inspired, keyboard-first web browser
 Altrum pairs the WebKitGTK 4.1 web engine with a character-cell interface:
 monospace everywhere, thin borders and a dark palette with an amber accent.
 .
 It offers tabs, an omnibox with a command palette, local history, bookmarks,
 downloads, find-in-page, zoom, printing, private windows, per-site
 permissions, privacy presets, local content blocking and generated ASCII
 artwork on the new-tab page.
 .
 This is an experimental alpha. It is not an anonymity or hardened browser.
EOF
# md5sums must be relative to the package root and listed in a stable order.
( cd "$DEBROOT" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 md5sum ) > "$DEBROOT/DEBIAN/md5sums"
chmod 0644 "$DEBROOT/DEBIAN/md5sums" "$DEBROOT/DEBIAN/control"
DEB="$DIST/altrum_${DEB_VERSION}_${ARCH}.deb"
rm -f "$DEB"
dpkg-deb --root-owner-group -Zxz --build "$DEBROOT" "$DEB" >/dev/null

# ------------------------------------------------------- Portable archive ---
NAME="altrum-${VERSION}-linux-x86_64"
PORT="$STAGE/portable/$NAME"
install -Dm755 "$BIN" "$PORT/altrum"
install -Dm644 packaging/altrum.desktop "$PORT/altrum.desktop"
install -Dm644 packaging/icons/altrum-256.png "$PORT/altrum.png"
install -Dm644 docs/PRIVACY-POLICY.md "$PORT/PRIVACY-POLICY.md"
install -Dm644 packaging/copyright "$PORT/copyright"
cat > "$PORT/README.txt" <<EOF
Altrum Browser ${VERSION} (experimental alpha) for Linux x86_64
============================================================

Run it without installing:
    ./altrum

Install it for your user (no root needed):
    mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
    install -m755 altrum ~/.local/bin/altrum
    install -m644 altrum.desktop ~/.local/share/applications/altrum.desktop
    install -m644 altrum.png ~/.local/share/icons/hicolor/256x256/apps/altrum.png
    # make sure ~/.local/bin is on your PATH

Requirements: the system WebKitGTK 4.1 and GTK 3 libraries (libwebkit2gtk-4.1-0,
libgtk-3-0t64 or libgtk-3-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0).
The web engine is not bundled; it is updated by your distribution.

Removing the program does not delete your browsing data:
    Existing Bowser profiles retain their old paths. See browser://about.
    ~/.config/altrum/          settings
    ~/.local/share/altrum/     history, bookmarks, session, cookies, permissions
    ~/.cache/altrum/           web caches
Delete those folders yourself if you want them gone.

This is an experimental alpha, not an anonymity or hardened browser.
Privacy policy: PRIVACY-POLICY.md.  No licence has been published yet; see
copyright.
EOF
( cd "$PORT" && LC_ALL=C sha256sum altrum altrum.desktop altrum.png > SHA256SUMS )
TARBALL="$DIST/${NAME}.tar.gz"
rm -f "$TARBALL"
tar -C "$STAGE/portable" --sort=name --owner=0 --group=0 --numeric-owner \
    --mtime="@${SOURCE_DATE_EPOCH}" -cf - "$NAME" | gzip -9n > "$TARBALL"

# ------------------------------------------------- Checksums and metadata ---
( cd "$DIST" && LC_ALL=C sha256sum "altrum_${DEB_VERSION}_${ARCH}.deb" "${NAME}.tar.gz" > SHA256SUMS )

# Hash of the exact files that determine the executable. Narrative docs,
# tests and verification notes can change later without making this stale.
snapshot_hash() {
    ( cd "$ROOT" && find "$@" -type f ! -path '*/__pycache__/*' -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1 )
}
BINARY_INPUTS="Cargo.toml Cargo.lock rust-toolchain.toml src"
PACKAGE_INPUTS="packaging tools/build-release.sh tools/build-package.sh tools/debian-version.sh CHANGELOG.md docs/PRIVACY-POLICY.md docs/MANUAL.md"
BINARY_INPUTS_SHA="$(snapshot_hash $BINARY_INPUTS)"
PACKAGE_INPUTS_SHA="$(snapshot_hash $PACKAGE_INPUTS)"
if [ -n "${ALTRUM_VCS_REVISION:-}" ]; then
    VCS_REVISION="$ALTRUM_VCS_REVISION"
elif git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    VCS_REVISION="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
else
    VCS_REVISION="none (workspace is not a git repository)"
fi
if [ -n "${ALTRUM_VCS_DIRTY:-}" ]; then
    VCS_DIRTY="$ALTRUM_VCS_DIRTY"
elif git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    if [ -n "$(git status --porcelain 2>/dev/null)" ]; then VCS_DIRTY="yes"; else VCS_DIRTY="no"; fi
else
    VCS_DIRTY="unknown (no git repository)"
fi
PROFILE_RELEASE="$(sed -n '/^\[profile.release\]/,/^\[/p' Cargo.toml | grep -v '^\[' | tr '\n' ' ' | sed 's/  */ /g; s/^ //; s/ $//')"

{
    echo "name: altrum"
    echo "version: $VERSION"
    echo "debian_version: $DEB_VERSION"
    echo "version_note: Cargo.toml holds the single application version; git tags use v<version>; the Debian version is derived by tools/debian-version.sh"
    echo "target: x86_64-unknown-linux-gnu"
    echo "package_architecture: $ARCH"
    echo "source_date_epoch: $SOURCE_DATE_EPOCH"
    echo "built_utc: $(date -u -d "@${SOURCE_DATE_EPOCH}" +%Y-%m-%dT%H:%M:%SZ)"
    echo "rustc: $(rustc --version 2>/dev/null || echo 'unknown (not on PATH at packaging time)')"
    echo "cargo: $(cargo --version 2>/dev/null || echo 'unknown')"
    echo "pkg-config webkit2gtk-4.1: $(pkg-config --modversion webkit2gtk-4.1 2>/dev/null || echo unknown)"
    echo "pkg-config gtk+-3.0: $(pkg-config --modversion gtk+-3.0 2>/dev/null || echo unknown)"
    echo "host: $(uname -srm)"
    echo "vcs_revision: $VCS_REVISION"
    echo "vcs_dirty: $VCS_DIRTY"
    echo "runtime_depends_deb: $DEB_DEPENDS"
    echo "runtime_recommends_deb: $DEB_RECOMMENDS"
    echo "engine_note: the WebKitGTK 4.1 and GTK 3 libraries are runtime dependencies from the distribution; they are not bundled in the package or the tarball"
    echo "build_command: tools/build-release.sh"
    echo "build_profile_release: ${PROFILE_RELEASE:-<defaults>}"
    echo "rustflags: local source paths remapped by release script; custom flags omitted for privacy"
    echo "binary_sha256: $(sha256sum "$BIN" | cut -d' ' -f1)"
    echo "binary_bytes: $(stat -c %s "$BIN")"
    echo "cargo_lock_sha256: $(sha256sum Cargo.lock | cut -d' ' -f1)"
    echo "binary_inputs: $BINARY_INPUTS"
    echo "binary_inputs_sha256: $BINARY_INPUTS_SHA"
    echo "package_inputs: $PACKAGE_INPUTS"
    echo "package_inputs_sha256: $PACKAGE_INPUTS_SHA"
    echo "snapshot_note: binary_inputs_sha256 and package_inputs_sha256 are hashes of the sorted sha256sum lines of exactly the files listed; they identify the source snapshot that produced this executable and these packages. Narrative docs, tests, artifacts and dist/ are not covered."
    echo "deb: $(basename "$DEB") $(sha256sum "$DEB" | cut -d' ' -f1) $(stat -c %s "$DEB")"
    echo "tarball: $(basename "$TARBALL") $(sha256sum "$TARBALL" | cut -d' ' -f1) $(stat -c %s "$TARBALL")"
} > "$DIST/build-metadata.txt"

echo "built:"
ls -l "$DIST"/altrum_*.deb "$DIST"/altrum-*.tar.gz "$DIST"/SHA256SUMS "$DIST"/build-metadata.txt