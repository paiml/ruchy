#!/usr/bin/env bash
# Puts the bashrs that is pinned here into a folder, after a check of its SHA-256.
# The version that a CI runner happens to have can find other errors.
#
# usage: scripts/fetch-bashrs.sh <folder>
#        scripts/fetch-bashrs.sh --self-test
set -euo pipefail
VERSION=8.0.0

resolve_sha() {
    local machine="$1"
    case "$machine" in
    x86_64) printf '%s\n' "10e539120f9a64ca2776b3471bdf3aba3a27a62928757df1442203dc963de463" ;;
    aarch64) printf '%s\n' "499bdf69c6831659f089c2ae9714d4231d238bcabfc3194d8b4a6442d8eb6da4" ;;
    *)
        echo "fetch-bashrs: no archive is pinned for $machine" >&2
        return 1
        ;;
    esac
}

is_hex64() {
    local val="$1"
    [[ "$val" =~ ^[0-9a-f]{64}$ ]]
}

verify_and_extract() {
    local archive_path="$1"
    local expected_sha="$2"
    local dest_dir="$3"
    sha256sum -c - <<<"$expected_sha  $archive_path" || return 1
    mkdir -p "$dest_dir" || return 1
    tar -xf "$archive_path" -C "$dest_dir" --strip-components=1 || return 1
}

self_test() {
    SELF_TEST_TMP=$(mktemp -d)
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT
    local st_dir="$SELF_TEST_TMP"

    # Anti-vacuity: pinned version and all architecture SHAs must be valid 64-hex digests.
    if [[ -z "$VERSION" ]]; then
        echo "FAIL: VERSION is empty" >&2
        return 1
    fi
    local sha_x86 sha_arm
    sha_x86=$(resolve_sha "x86_64")
    sha_arm=$(resolve_sha "aarch64")
    if ! is_hex64 "$sha_x86" || ! is_hex64 "$sha_arm"; then
        echo "FAIL: invalid pinned SHA-256" >&2
        return 1
    fi

    # Positive control: valid tar.gz verifies and extracts with --strip-components=1.
    mkdir -p "$st_dir/src/bashrs-pkg"
    printf '#!/usr/bin/env bash\necho bashrs %s\n' "$VERSION" >"$st_dir/src/bashrs-pkg/bashrs"
    chmod +x "$st_dir/src/bashrs-pkg/bashrs"
    tar -czf "$st_dir/ok.tar.gz" -C "$st_dir/src" bashrs-pkg
    local ok_sha
    ok_sha=$(sha256sum "$st_dir/ok.tar.gz" | awk '{ print $1 }')
    verify_and_extract "$st_dir/ok.tar.gz" "$ok_sha" "$st_dir/dest_ok" >/dev/null
    if [[ ! -f "$st_dir/dest_ok/bashrs" ]]; then
        echo "FAIL: positive control did not extract bashrs" >&2
        return 1
    fi

    # Negative control 1: tampered archive must fail verification and leave destination unpopulated.
    cp "$st_dir/ok.tar.gz" "$st_dir/bad.tar.gz"
    printf 'X' >>"$st_dir/bad.tar.gz"
    if verify_and_extract "$st_dir/bad.tar.gz" "$ok_sha" "$st_dir/dest_bad" >/dev/null 2>&1; then
        echo "FAIL: tampered archive unexpectedly passed verification" >&2
        return 1
    fi
    if [[ -e "$st_dir/dest_bad/bashrs" || -d "$st_dir/dest_bad" ]]; then
        echo "FAIL: tampered archive populated destination" >&2
        return 1
    fi

    # Negative control 2: unsupported architecture must fail.
    if resolve_sha "mips64" >/dev/null 2>&1; then
        echo "FAIL: unsupported arch unexpectedly resolved" >&2
        return 1
    fi

    echo "SELF-TEST OK: fetch-bashrs.sh self-test passed"
}

if [[ "${1:-}" == "--self-test" ]]; then
    self_test
    exit 0
fi

if [[ $# -ne 1 || -z "${1:-}" ]]; then
    echo "usage: $0 <folder>" >&2
    exit 2
fi

MACHINE=$(uname -m)
SHA=$(resolve_sha "$MACHINE")
ARCHIVE="bashrs-v${VERSION}-${MACHINE}-unknown-linux-musl.tar.gz"
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/paiml/bashrs/releases/download/v${VERSION}/${ARCHIVE}" -o "$DIR/$ARCHIVE"
TO=$(realpath -m -- "$1")
verify_and_extract "$DIR/$ARCHIVE" "$SHA" "$TO"
"$TO/bashrs" --version
