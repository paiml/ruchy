#!/usr/bin/env bash
# What Ruchy itself checks of a release, from one checkout of its tag:
#   package         cargo packs it, under the version of the tag
#   suite           every test target and the doc tests, in the checkout
#   installs        the package builds with its lock file, and the binary checks, runs and faults
#   package_builds  the tests that are in the package compile where it is unpacked
#   package_tests   and pass there
# One line for each; the status is 0 when all are ok. Nothing is published.
#
# usage: scripts/release-check.sh TAG   (or, before there is a tag, a commit)
#
#   RUCHY_REPO  where the tag is taken from; without it this repository, as it is on this machine
#   TMPDIR      a folder with 8 GB of room; what is made there is removed at the end
#
# Needs git, curl, a C linker and Rust by rustup. On a machine with nothing else on it:
#   docker run --rm --init -v "$PWD/scripts":/s:ro -e RUCHY_REPO=https://github.com/paiml/ruchy.git \
#     rust:1.95 /s/release-check.sh TAG
set -euo pipefail
TAG=${1:?usage: scripts/release-check.sh TAG}
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=${RUCHY_REPO:-$HERE/..}
WORK=$(mktemp -d "${TMPDIR:-/tmp}/ruchy-release.XXXXXX")
trap 'rm -rf "${WORK:?}"' EXIT
SRC=$WORK/src PACKED=$WORK/packed BIN=$WORK/bin
declare -A PID
FAILED=0

# start NAME: the function of that name, beside whatever else runs. The last line it writes is
# what is told of it.
start() {
    local name=$1
    (
        SECONDS=0
        trap '{ set +x; } 2>/dev/null; echo "$SECONDS" >"$WORK/$name.seconds"' EXIT
        "$name" >"$WORK/$name.log" 2>&1
    ) &
    PID[$name]=$!
}

# finish NAME...: waits for each, and tells how it went.
finish() {
    local name said
    for name in "$@"; do
        said=ok
        wait "${PID[$name]}" || said=FAIL
        printf '%-4s %-14s %4d s  %s\n' "$said" "$name" "$(<"$WORK/$name.seconds")" "$(tail -n 1 "$WORK/$name.log")"
        if [ "$said" = FAIL ]; then
            FAILED=1
            { grep -aE '^error|^ +(FAIL|TIMEOUT|SIG)|panicked' || true; } <"$WORK/$name.log" | sort -u | tail -n 40
        fi
    done
}

package() {
    [[ $TAG != v[0-9]* || $TAG = "v$VERSION" ]] || { echo "error: $TAG is of version $VERSION"; exit 1; }
    cd "$SRC"
    # `installs` and `package_builds` build what is packed, so cargo does not have to.
    cargo package --locked --no-verify --target-dir "$WORK/pack"
    mkdir "$PACKED"
    tar -xzf "$WORK/pack/package/ruchy-$VERSION.crate" -C "$PACKED" --strip-components=1
    echo "ruchy $VERSION, $(find "$PACKED" -type f | wc -l) files"
}

at() { cd "$1" && export CARGO_TARGET_DIR="$WORK/$2"; }
# The programs that the tests give to rustc are built once for the checkout and the package, as in
# CI, and each test runs them.
nextest() { PATH="$WORK/rustc-bin:$PATH" "$BIN/cargo-nextest" nextest run --locked "$@" 2>&1; }
# All tests and the doc tests of the folder, and how many there were.
all_tests() {
    nextest --no-fail-fast "$@" | tee "$CARGO_TARGET_DIR.txt"
    cargo test --locked --doc
    grep -a 'tests run:' "$CARGO_TARGET_DIR.txt" | sed 's/.*\] *//'
}
suite() { at "$SRC" suite-target; all_tests --profile ci; }
package_builds() {
    at "$PACKED" packed-target
    nextest --no-run
    echo built
}
package_tests() { at "$PACKED" packed-target; all_tests; }
installs() {
    local ruchy=$WORK/root/bin/ruchy status=0
    cargo install --locked --path "$PACKED" --root "$WORK/root" --target-dir "$WORK/release"
    cd "$WORK"
    set -x # The last line of the log then is what failed.
    [[ $("$ruchy" --version) == *"$VERSION"* ]]
    printf 'def double (x : Int) : Int := x * 2\n\ndef main : Int := double 21\n' >double.ruchy
    "$ruchy" check double.ruchy
    [ "$("$ruchy" run double.ruchy)" = 42 ]
    printf 'def main : Int := [1, 2, 3][999]\n' >fault.ruchy
    "$ruchy" run fault.ruchy 2>fault.txt || status=$?
    [ "$status $(<fault.txt)" = "3 fault.ruchy: fault: index 999 is outside a vector of length 3" ]
    "$ruchy" --version
}

git clone --quiet "$REPO" "$SRC"
git -C "$SRC" checkout --quiet --detach "$TAG"
VERSION=$(awk -F'"' '/^version = "/ { print $2; exit }' "$SRC/Cargo.toml")
echo "$TAG is $(git -C "$SRC" rev-parse HEAD), $(rustc --version)"
"$HERE/fetch-nextest.sh" "$BIN" >/dev/null
"$SRC/scripts/fetch-wasmtime.sh" "$WORK/wasmtime" >/dev/null
export RUCHY_REQUIRE_WASMTIME=1 RUCHY_WASMTIME=$WORK/wasmtime/wasmtime
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
mkdir "$WORK/rustc-bin"
ln -s "$SRC/scripts/rustc-cache.sh" "$WORK/rustc-bin/rustc"
RUSTC_REAL=$(rustup which rustc)
RUSTC_VERSION=$("$RUSTC_REAL" -vV; cc --version)
export RUSTC_REAL RUSTC_VERSION RUSTC_CACHE=$WORK/rustc-cache

start package
finish package
[ "$FAILED" = 0 ] || exit 1
for name in suite installs package_builds; do start $name; done
finish installs package_builds suite
# Not beside the suite: some tests compare times, and what the suite built is there by now.
start package_tests
finish package_tests
exit "$FAILED"
