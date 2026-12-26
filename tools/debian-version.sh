#!/usr/bin/env bash
# Convert Bowser's application version (SemVer, kept in Cargo.toml) into a
# Debian package version, and test that conversion.
#
#   Debian package  ->  tools/debian-version.sh 0.1.0-alpha.1   (prints 0.1.0~alpha.1)
#   regression test ->  tools/debian-version.sh --self-test
#   sourced         ->  bowser_debian_version <version>
#
# Why: Debian compares 0.1.0-alpha.1 as NEWER than 0.1.0, which would block
# an ordinary upgrade from a pre-release to the final release. Debian's `~`
# sorts before everything, so 0.1.0~alpha.1 sorts before 0.1.0.
#
# Rules (deliberately small and strict — this is not a general SemVer tool):
#   * build metadata after "+" is dropped (Debian has no equivalent);
#   * a core of at least three dot-separated numeric components is required;
#   * a pre-release after the first "-" becomes the part after "~";
#   * "-" inside the pre-release is rewritten to "." and any character
#     outside [0-9A-Za-z.] is rejected. Bowser only uses alpha.N, beta.N and
#     rc.N, for which the Debian and SemVer orders agree.
set -u

bowser_debian_version() {
    local version="${1:-}"
    version="${version%%+*}"
    local core pre=""
    if [[ "$version" == *-* ]]; then
        core="${version%%-*}"
        pre="${version#*-}"
        # "1.2.3-" has a separator but no pre-release: invalid.
        [[ -n "$pre" ]] || return 1
    else
        core="$version"
    fi
    [[ "$core" =~ ^[0-9]+(\.[0-9]+){2,}$ ]] || return 1
    if [[ -z "$pre" ]]; then
        printf '%s\n' "$core"
        return 0
    fi
    pre="${pre//-/.}"
    [[ "$pre" =~ ^[0-9A-Za-z]+(\.[0-9A-Za-z]+)*$ ]] || return 1
    printf '%s~%s\n' "$core" "$pre"
}

bowser_debian_version_self_test() {
    local failed=0
    expect() {
        local input="$1" want="$2" got
        if ! got="$(bowser_debian_version "$input")"; then
            echo "FAIL: '$input' was rejected, expected $want" >&2
            failed=$((failed + 1))
            return
        fi
        if [ "$got" != "$want" ]; then
            echo "FAIL: '$input' -> '$got', expected '$want'" >&2
            failed=$((failed + 1))
        fi
    }
    reject() {
        local input="$1"
        if bowser_debian_version "$input" >/dev/null 2>&1; then
            echo "FAIL: '$input' was accepted, expected rejection" >&2
            failed=$((failed + 1))
        fi
    }

    # Conversion table.
    expect "0.1.0-alpha.1" "0.1.0~alpha.1"
    expect "0.1.0-alpha.2" "0.1.0~alpha.2"
    expect "0.1.0-beta.1" "0.1.0~beta.1"
    expect "0.1.0-rc.1" "0.1.0~rc.1"
    expect "0.1.0" "0.1.0"
    expect "0.2.0-alpha.1" "0.2.0~alpha.1"
    expect "1.0.0-rc.1+build.7" "1.0.0~rc.1"
    expect "0.1.0-alpha.10" "0.1.0~alpha.10"
    expect "10.20.30-beta.2" "10.20.30~beta.2"
    expect "1.2.3-alpha-1" "1.2.3~alpha.1"
    reject ""
    reject "v0.1.0"
    reject "1.2"
    reject "1.2.3-"
    reject "1.2.3-alpha_1"
    reject "1.2.3-alpha.1 rc"
    reject "0.1.0-alpha.1/../../etc"

    # The application version currently in Cargo.toml must convert, and a
    # pre-release must be a Debian pre-release.
    local cargo_version
    cargo_version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "${BASH_SOURCE[0]}")/../Cargo.toml" | head -n 1)"
    if [ -z "$cargo_version" ]; then
        echo "FAIL: could not read version from Cargo.toml" >&2
        failed=$((failed + 1))
    elif ! bowser_debian_version "$cargo_version" >/dev/null; then
        echo "FAIL: Cargo.toml version '$cargo_version' does not convert" >&2
        failed=$((failed + 1))
    fi

    # Ordering, checked by dpkg itself when it is available.
    if command -v dpkg >/dev/null 2>&1; then
        local older newer
        for pair in \
            "0.1.0~alpha.1 0.1.0~alpha.2" \
            "0.1.0~alpha.2 0.1.0~beta.1" \
            "0.1.0~beta.1 0.1.0~rc.1" \
            "0.1.0~rc.1 0.1.0" \
            "0.1.0~alpha.1 0.1.0" \
            "0.1.0~alpha.2 0.1.0~alpha.10" \
            "0.1.0~alpha.1 0.1.0~alpha.1+b1" \
            "0.1.0~rc.1 0.1.0~rc.2" \
            "0.1.0~alpha.1 0.2.0~alpha.1" \
            "0.1.0 0.1.1~alpha.1"; do
            older="${pair%% *}"
            newer="${pair#* }"
            if ! dpkg --compare-versions "$older" lt "$newer"; then
                echo "FAIL: dpkg does not order $older < $newer" >&2
                failed=$((failed + 1))
            fi
        done
        # The defect this conversion fixes: the old hyphenated version sorted
        # ABOVE the final release.
        if dpkg --compare-versions "0.1.0-alpha.1" lt "0.1.0"; then
            echo "FAIL: expected 0.1.0-alpha.1 (old scheme) to sort above 0.1.0" >&2
            failed=$((failed + 1))
        fi
        # Every converted pre-release of this application version must sort
        # below the bare version and must not equal it.
        if [ -n "${cargo_version:-}" ]; then
            local deb_version
            deb_version="$(bowser_debian_version "$cargo_version")"
            if [ "$deb_version" != "$cargo_version" ] && ! dpkg --compare-versions "$deb_version" lt "${cargo_version%%-*}"; then
                echo "FAIL: converted version $deb_version does not sort below ${cargo_version%%-*}" >&2
                failed=$((failed + 1))
            fi
        fi
    else
        echo "note: dpkg not found; ordering comparisons were skipped" >&2
    fi

    if [ "$failed" -ne 0 ]; then
        echo "debian-version self-test: $failed failure(s)" >&2
        return 1
    fi
    echo "debian-version self-test: all checks passed"
    return 0
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    case "${1:-}" in
        --self-test) bowser_debian_version_self_test ;;
        -h|--help) sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//' ;;
        "") echo "usage: $0 <app-version> | --self-test" >&2; exit 2 ;;
        *)
            out="$(bowser_debian_version "$1")" || { echo "invalid application version: $1" >&2; exit 1; }
            printf '%s\n' "$out"
            ;;
    esac
fi
