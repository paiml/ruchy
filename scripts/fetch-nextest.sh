#!/usr/bin/env bash
# Puts the cargo-nextest that is pinned here into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-nextest.sh <folder>
#        scripts/fetch-nextest.sh --self-test
set -euo pipefail
TAG=cargo-nextest-0.9.154

resolve_sha() {
    local machine="$1"
    case "$machine" in
    x86_64) printf '%s\n' "4168dffaa1d41dd9490c7027e4f59fe654d0a139cebcc96bf418d42c7c4b0e31" ;;
    aarch64) printf '%s\n' "991bd6d0abb41769429936b95e3ae3f925e61a6098cc205d73aca3b1bffabe80" ;;
    *)
        echo "fetch-nextest: no archive is pinned for $machine" >&2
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
    tar -xf "$archive_path" -C "$dest_dir" || return 1
}

self_test() {
    SELF_TEST_TMP=$(mktemp -d)
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT
    local st_dir="$SELF_TEST_TMP"

    # Anti-vacuity: pinned tag and all architecture SHAs must be valid 64-hex digests.
    if [[ -z "$TAG" ]]; then
        echo "FAIL: TAG is empty" >&2
        return 1
    fi
    local sha_x86 sha_arm
    sha_x86=$(resolve_sha "x86_64")
    sha_arm=$(resolve_sha "aarch64")
    if ! is_hex64 "$sha_x86" || ! is_hex64 "$sha_arm"; then
        echo "FAIL: invalid pinned SHA-256" >&2
        return 1
    fi

    # Positive control: valid tar.gz verifies and extracts cargo-nextest.
    mkdir -p "$st_dir/src"
    printf '#!/usr/bin/env bash\necho %s\n' "$TAG" >"$st_dir/src/cargo-nextest"
    chmod +x "$st_dir/src/cargo-nextest"
    tar -czf "$st_dir/ok.tar.gz" -C "$st_dir/src" cargo-nextest
    local ok_sha
    ok_sha=$(sha256sum "$st_dir/ok.tar.gz" | awk '{ print $1 }')
    verify_and_extract "$st_dir/ok.tar.gz" "$ok_sha" "$st_dir/dest_ok" >/dev/null
    if [[ ! -f "$st_dir/dest_ok/cargo-nextest" ]]; then
        echo "FAIL: positive control did not extract cargo-nextest" >&2
        return 1
    fi

    # Negative control 1: tampered archive must fail verification and leave destination unpopulated.
    cp "$st_dir/ok.tar.gz" "$st_dir/bad.tar.gz"
    printf 'X' >>"$st_dir/bad.tar.gz"
    if verify_and_extract "$st_dir/bad.tar.gz" "$ok_sha" "$st_dir/dest_bad" >/dev/null 2>&1; then
        echo "FAIL: tampered archive unexpectedly passed verification" >&2
        return 1
    fi
    if [[ -e "$st_dir/dest_bad/cargo-nextest" || -d "$st_dir/dest_bad" ]]; then
        echo "FAIL: tampered archive populated destination" >&2
        return 1
    fi

    # Negative control 2: unsupported architecture must fail.
    if resolve_sha "sparc64" >/dev/null 2>&1; then
        echo "FAIL: unsupported arch unexpectedly resolved" >&2
        return 1
    fi

    echo "SELF-TEST OK: fetch-nextest.sh self-test passed"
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
ARCHIVE="${TAG}-${MACHINE}-unknown-linux-gnu.tar.gz"
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/nextest-rs/nextest/releases/download/${TAG}/${ARCHIVE}" -o "$DIR/$ARCHIVE"
TO=$(realpath -m -- "$1")
verify_and_extract "$DIR/$ARCHIVE" "$SHA" "$TO"
"$TO/cargo-nextest" nextest --version
