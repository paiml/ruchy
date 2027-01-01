#!/usr/bin/env bash
# Puts the Lean that lean/lean.pin names into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-lean.sh <folder>
#        scripts/fetch-lean.sh --self-test
#
# Of its library only `Init` is there, a fifth of the whole: Ruchy's proofs import nothing else,
# and Lean stops at an import that it does not find. To build with `lake`, take the whole archive.
set -euo pipefail
PIN=$(dirname "$0")/../lean/lean.pin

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
    tar --zstd -xf "$archive_path" -C "$dest_dir" --strip-components=1 \
        --exclude='*/lib/lean/Lean' --exclude='*/lib/lean/Std' --exclude='*/lib/lean/Lake' --exclude='*.a' || return 1
}

self_test() {
    if ! command -v zstd >/dev/null 2>&1; then
        echo "FAIL: zstd is required for fetch-lean.sh --self-test" >&2
        return 1
    fi

    SELF_TEST_TMP=$(mktemp -d)
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT
    local st_dir="$SELF_TEST_TMP"

    # Anti-vacuity: real lean/lean.pin must have version and valid 64-hex SHAs for supported targets.
    read_pin "$PIN" "x86_64-linux"
    read_pin "$PIN" "aarch64-linux"

    # Positive control: valid tar.zst verifies, extracts Init/bin, and excludes Lean/Std/Lake/*.a.
    mkdir -p "$st_dir/src/lean-pkg/bin" \
        "$st_dir/src/lean-pkg/lib/lean/Init" \
        "$st_dir/src/lean-pkg/lib/lean/Lean" \
        "$st_dir/src/lean-pkg/lib/lean/Std" \
        "$st_dir/src/lean-pkg/lib/lean/Lake"
    printf '#!/usr/bin/env bash\nprintf "Lean (version %s, test)\\n"\n' "$VERSION" >"$st_dir/src/lean-pkg/bin/lean"
    chmod +x "$st_dir/src/lean-pkg/bin/lean"
    printf 'init\n' >"$st_dir/src/lean-pkg/lib/lean/Init/Core.olean"
    printf 'lean\n' >"$st_dir/src/lean-pkg/lib/lean/Lean/Meta.olean"
    printf 'std\n' >"$st_dir/src/lean-pkg/lib/lean/Std/Data.olean"
    printf 'lake\n' >"$st_dir/src/lean-pkg/lib/lean/Lake/Build.olean"
    printf 'archive\n' >"$st_dir/src/lean-pkg/lib/libfoo.a"
    tar --zstd -cf "$st_dir/ok.tar.zst" -C "$st_dir/src" lean-pkg
    local ok_sha
    ok_sha=$(sha256sum "$st_dir/ok.tar.zst" | awk '{ print $1 }')
    verify_and_extract "$st_dir/ok.tar.zst" "$ok_sha" "$st_dir/dest_ok" >/dev/null
    if [[ ! -f "$st_dir/dest_ok/bin/lean" || ! -f "$st_dir/dest_ok/lib/lean/Init/Core.olean" ]]; then
        echo "FAIL: positive control missing expected Lean payload" >&2
        return 1
    fi
    if [[ -e "$st_dir/dest_ok/lib/lean/Lean" || -e "$st_dir/dest_ok/lib/lean/Std" || -e "$st_dir/dest_ok/lib/lean/Lake" || -e "$st_dir/dest_ok/lib/libfoo.a" ]]; then
        echo "FAIL: positive control failed to exclude Lean/Std/Lake/*.a" >&2
        return 1
    fi

    # Negative control 1: tampered archive must fail verification and leave destination unpopulated.
    cp "$st_dir/ok.tar.zst" "$st_dir/bad.tar.zst"
    printf 'X' >>"$st_dir/bad.tar.zst"
    if verify_and_extract "$st_dir/bad.tar.zst" "$ok_sha" "$st_dir/dest_bad" >/dev/null 2>&1; then
        echo "FAIL: tampered archive unexpectedly passed verification" >&2
        return 1
    fi
    if [[ -e "$st_dir/dest_bad/bin/lean" || -d "$st_dir/dest_bad" ]]; then
        echo "FAIL: tampered archive populated destination" >&2
        return 1
    fi

    # Negative control 2: invalid arch, empty pin, and path-traversal archive names must fail.
    if read_pin "$PIN" "mips64-linux" >/dev/null 2>&1; then
        echo "FAIL: unsupported arch unexpectedly resolved" >&2
        return 1
    fi
    : >"$st_dir/empty.pin"
    if read_pin "$st_dir/empty.pin" "x86_64-linux" >/dev/null 2>&1; then
        echo "FAIL: empty pin unexpectedly resolved" >&2
        return 1
    fi
    printf 'version 4.37.1\nx86_64-linux %s ../evil.tar.zst\n' "$ok_sha" >"$st_dir/trav1.pin"
    if read_pin "$st_dir/trav1.pin" "x86_64-linux" >/dev/null 2>&1; then
        echo "FAIL: ../evil archive name unexpectedly accepted" >&2
        return 1
    fi
    printf 'version 4.37.1\nx86_64-linux %s foo/bar.tar.zst\n' "$ok_sha" >"$st_dir/trav2.pin"
    if read_pin "$st_dir/trav2.pin" "x86_64-linux" >/dev/null 2>&1; then
        echo "FAIL: foo/bar archive name unexpectedly accepted" >&2
        return 1
    fi

    echo "SELF-TEST OK: fetch-lean.sh self-test passed"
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
curl -fsSL "https://github.com/leanprover/lean4/releases/download/v${VERSION}/${ARCHIVE}" -o "$DIR/$ARCHIVE"
TO=$(realpath -m -- "$1")
verify_and_extract "$DIR/$ARCHIVE" "$SHA" "$TO"
"$TO/bin/lean" --version | tee /dev/stderr | grep -qF "version $VERSION,"
