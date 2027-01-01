#!/usr/bin/env bash
# Puts the wasmtime that wasm/runtime.pin names into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-wasmtime.sh <folder>
#        scripts/fetch-wasmtime.sh --self-test
set -euo pipefail
PIN=$(dirname "$0")/../wasm/runtime.pin

is_hex64() {
    local val="$1"
    [[ "$val" =~ ^[0-9a-f]{64}$ ]]
}

read_pin() {
    local pin_file="$1"
    local target="$2"
    if [[ ! -f "$pin_file" ]]; then
        echo "pin file not found: $pin_file" >&2
        return 1
    fi
    VERSION=$(awk '$1 == "version" { print $2 }' "$pin_file")
    if [[ -z "$VERSION" ]]; then
        echo "no version in $pin_file" >&2
        return 1
    fi
    SHA=''
    ARCHIVE=''
    read -r SHA ARCHIVE < <(awk -v t="$target" '$1 == t { print $2, $3 }' "$pin_file") || true
    case "$ARCHIVE" in
    */* | *..* | "")
        echo "no archive for this machine in $pin_file" >&2
        return 1
        ;;
    *) ;;
    esac
    if ! is_hex64 "$SHA"; then
        echo "invalid sha256 ($target) in $pin_file" >&2
        return 1
    fi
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

    # Anti-vacuity: real wasm/runtime.pin must have version and valid 64-hex SHAs for supported targets.
    read_pin "$PIN" "x86_64-linux"
    read_pin "$PIN" "aarch64-linux"

    # Positive control: valid tar archive verifies and extracts with --strip-components=1.
    mkdir -p "$st_dir/src/wasmtime-pkg"
    printf '#!/usr/bin/env bash\nprintf "wasmtime %s\\n"\n' "$VERSION" >"$st_dir/src/wasmtime-pkg/wasmtime"
    chmod +x "$st_dir/src/wasmtime-pkg/wasmtime"
    tar -czf "$st_dir/ok.tar.gz" -C "$st_dir/src" wasmtime-pkg
    local ok_sha
    ok_sha=$(sha256sum "$st_dir/ok.tar.gz" | awk '{ print $1 }')
    verify_and_extract "$st_dir/ok.tar.gz" "$ok_sha" "$st_dir/dest_ok" >/dev/null
    if [[ ! -f "$st_dir/dest_ok/wasmtime" ]]; then
        echo "FAIL: positive control did not extract wasmtime" >&2
        return 1
    fi

    # Negative control 1: tampered archive must fail verification and leave destination unpopulated.
    cp "$st_dir/ok.tar.gz" "$st_dir/bad.tar.gz"
    printf 'X' >>"$st_dir/bad.tar.gz"
    if verify_and_extract "$st_dir/bad.tar.gz" "$ok_sha" "$st_dir/dest_bad" >/dev/null 2>&1; then
        echo "FAIL: tampered archive unexpectedly passed verification" >&2
        return 1
    fi
    if [[ -e "$st_dir/dest_bad/wasmtime" || -d "$st_dir/dest_bad" ]]; then
        echo "FAIL: tampered archive populated destination" >&2
        return 1
    fi

    # Negative control 2: invalid arch, empty pin, and path-traversal archive names must fail.
    if read_pin "$PIN" "riscv64-linux" >/dev/null 2>&1; then
        echo "FAIL: unsupported arch unexpectedly resolved" >&2
        return 1
    fi
    : >"$st_dir/empty.pin"
    if read_pin "$st_dir/empty.pin" "x86_64-linux" >/dev/null 2>&1; then
        echo "FAIL: empty pin unexpectedly resolved" >&2
        return 1
    fi
    printf 'version 51.0.2\nx86_64-linux %s ../evil.tar.xz\n' "$ok_sha" >"$st_dir/trav1.pin"
    if read_pin "$st_dir/trav1.pin" "x86_64-linux" >/dev/null 2>&1; then
        echo "FAIL: ../evil archive name unexpectedly accepted" >&2
        return 1
    fi
    printf 'version 51.0.2\nx86_64-linux %s foo/bar.tar.xz\n' "$ok_sha" >"$st_dir/trav2.pin"
    if read_pin "$st_dir/trav2.pin" "x86_64-linux" >/dev/null 2>&1; then
        echo "FAIL: foo/bar archive name unexpectedly accepted" >&2
        return 1
    fi

    echo "SELF-TEST OK: fetch-wasmtime.sh self-test passed"
}

if [[ "${1:-}" == "--self-test" ]]; then
    self_test
    exit 0
fi

if [[ $# -ne 1 || -z "${1:-}" ]]; then
    echo "usage: $0 <folder>" >&2
    exit 2
fi

read_pin "$PIN" "$(uname -m)-linux"
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/bytecodealliance/wasmtime/releases/download/v${VERSION}/${ARCHIVE}" -o "$DIR/$ARCHIVE"
TO=$(realpath -m -- "$1")
verify_and_extract "$DIR/$ARCHIVE" "$SHA" "$TO"
"$TO/wasmtime" --version
