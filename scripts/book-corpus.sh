#!/usr/bin/env bash
# PMAT-136 -- run the BUILT binary over the examples and the book corpora.
#
# Subject: this tree's examples/ (gating) plus the sibling book repos
# (informational -- they are other repos' trees and their red is their ticket,
# but a MISSING corpus is always recorded, never silently skipped).
#
# Each file is checked with `timeout 10 <bin> check <file>`; the timeout is the
# hang guard (CLAUDE.md, Ruchy Execution Safety Protocol).
#
# Usage:
#   bash scripts/book-corpus.sh            # build (or $RUCHY_BIN) and check every file
#   bash scripts/book-corpus.sh --dry-run  # list the files and corpora, build nothing
#   bash scripts/book-corpus.sh --self-test # run self-contained verification
#
# Environment:
#   RUCHY_BIN         path to the binary to exercise (else cargo build --release)
#   CARGO_TARGET_DIR  honoured when locating the built binary
#
# Exit: 1 if any file under examples/ fails `check` (or the build fails), else 0.

set -u -o pipefail

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
ROOT=${BOOK_CORPUS_ROOT:-$(CDPATH='' cd -- "$SCRIPT_DIR/.." && pwd)}
SIBLINGS="ruchy-book ruchy-cookbook rosetta-ruchy ruchy-repl-demos"
MISSING=""
PRESENT=""
VARIANTS=""

prepare_variants() {
    VARIANTS=$(mktemp -d) || exit 1
    trap 'if [ -n "${VARIANTS:-}" ] && [ "$VARIANTS" != "/" ]; then rm -rf "${VARIANTS:?}"; fi' EXIT
    bash "$SCRIPT_DIR/examples.sh" "$ROOT/examples/wasm" "$VARIANTS" || exit 1
    for kept in "$ROOT"/examples/wasm/*.ruchy; do
        [ -e "$kept" ] || continue
        rm -f "$VARIANTS/$(basename "$kept")"
    done
}

usage() {
    echo "usage: bash scripts/book-corpus.sh [--dry-run|--self-test]" >&2
}

# Print every *.ruchy file under a directory, sorted; nothing if it is absent.
corpus_files() {
    local dir=$1
    [ -d "$dir" ] || return 0
    find "$dir" -type f -name '*.ruchy' | sort
    # examples/wasm holds one program of each kind; its table gives the others.
    [ "$dir" != "$ROOT/examples" ] || find "$VARIANTS" -type f -name '*.ruchy' | sort
}

# Split the sibling corpora into PRESENT and MISSING. Called in the current
# shell, never in a command substitution: a subshell would lose MISSING, and a
# corpus that was never looked at would read as a corpus with no findings.
scan_siblings() {
    local name dir parent
    parent=$(dirname "$ROOT")
    for name in $SIBLINGS; do
        dir="$parent/$name"
        if [ -d "$dir" ]; then
            PRESENT="$PRESENT $dir"
        else
            MISSING="$MISSING $name"
        fi
    done
}

# The binary to exercise: $RUCHY_BIN, else a release build of this tree.
resolve_bin() {
    local target_dir
    if [ -n "${RUCHY_BIN:-}" ]; then
        echo "$RUCHY_BIN"
        return 0
    fi
    target_dir=${CARGO_TARGET_DIR:-$ROOT/target}
    (cd "$ROOT" && cargo build --release) >&2 || return 1
    echo "$target_dir/release/ruchy"
}

# Check every file on stdin; report each failure on stderr; echo "<pass> <fail>".
check_files() {
    local bin=$1 label=$2 pass=0 fail=0 file
    while IFS= read -r file; do
        [ -n "$file" ] || continue
        if timeout 10 "$bin" check "$file" > /dev/null 2>&1; then
            pass=$((pass + 1))
        else
            fail=$((fail + 1))
            echo "  fail($label) $file" >&2
        fi
    done
    echo "$pass $fail"
}

summary() {
    local files=$1 pass=$2 fail=$3 missing
    missing=$(echo "$MISSING" | tr -s ' ' ',' | sed 's/^,//; s/,$//')
    echo "files=$files pass=$pass fail=$fail missing_corpora=[$missing]"
}

dry_run() {
    local dir all
    prepare_variants
    all=$(corpus_files "$ROOT/examples")
    scan_siblings
    for dir in $PRESENT; do
        echo "corpus $dir"
        all="$all"$'\n'$(corpus_files "$dir")
    done
    printf '%s\n' "$all" | sed '/^$/d'
    # not-run, not 0: a dry run has measured nothing, and a zero would read
    # as a measurement that found nothing wrong.
    summary "$(printf '%s\n' "$all" | sed '/^$/d' | wc -l)" not-run not-run
    exit 0
}

full_run() {
    local bin dir counts examples_fail total_pass=0 total_fail=0 files=0
    prepare_variants
    bin=$(resolve_bin) || { echo "FAIL cannot build or locate the ruchy binary"; exit 1; }
    scan_siblings
    counts=$(corpus_files "$ROOT/examples" | check_files "$bin" examples)
    examples_fail=$(echo "$counts" | cut -d' ' -f2)
    total_pass=$(echo "$counts" | cut -d' ' -f1)
    total_fail=$examples_fail
    for dir in $PRESENT; do
        counts=$(corpus_files "$dir" | check_files "$bin" "$(basename "$dir")")
        total_pass=$((total_pass + $(echo "$counts" | cut -d' ' -f1)))
        total_fail=$((total_fail + $(echo "$counts" | cut -d' ' -f2)))
    done
    files=$((total_pass + total_fail))
    summary "$files" "$total_pass" "$total_fail"
    if [ "$files" -eq 0 ]; then
        echo "FAIL book-corpus: zero corpus files found" >&2
        exit 1
    fi
    [ "$examples_fail" -eq 0 ] || exit 1
    exit 0
}

SELF_TEST_TMP=""

self_test() {
    local st_tmp fake_root fake_bin out empty_root err_out rc=0
    SELF_TEST_TMP=$(mktemp -d) || exit 1
    st_tmp="$SELF_TEST_TMP"
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    fake_root="$st_tmp/repo"
    mkdir -p "$fake_root/examples/wasm" "$st_tmp/ruchy-book" "$st_tmp/bin"
    printf 'let a = 1\n' > "$fake_root/examples/ok.ruchy"
    printf 'let w = 1\n' > "$fake_root/examples/wasm/base.ruchy"
    printf '= base.ruchy 1\nv2.ruchy 2\n' > "$fake_root/examples/wasm/variants.txt"
    printf 'let b = 1\n' > "$st_tmp/ruchy-book/book.ruchy"

    fake_bin="$st_tmp/bin/fake-ruchy"
    cat > "$fake_bin" <<'EOF'
#!/usr/bin/env bash
if [ "${1:-}" != "check" ] || [ ! -f "${2:-}" ]; then
    exit 2
fi
if grep -q 'FAIL_ME' "$2"; then
    exit 1
fi
exit 0
EOF
    chmod +x "$fake_bin"

    # (a) Positive control: full run passes and records present/missing siblings.
    out=$(BOOK_CORPUS_ROOT="$fake_root" RUCHY_BIN="$fake_bin" bash "$SCRIPT_DIR/book-corpus.sh") || {
        echo "SELF-TEST FAIL: positive full run failed" >&2
        exit 1
    }
    case "$out" in
        *"files=4 pass=4 fail=0 missing_corpora=[ruchy-cookbook,rosetta-ruchy,ruchy-repl-demos]"*) ;;
        *)
            echo "SELF-TEST FAIL: unexpected positive summary: $out" >&2
            exit 1
            ;;
    esac

    # (b) Positive control: --dry-run lists files and reports not-run.
    out=$(BOOK_CORPUS_ROOT="$fake_root" bash "$SCRIPT_DIR/book-corpus.sh" --dry-run) || {
        echo "SELF-TEST FAIL: --dry-run failed" >&2
        exit 1
    }
    case "$out" in
        *"pass=not-run fail=not-run"*) ;;
        *)
            echo "SELF-TEST FAIL: --dry-run missing not-run summary: $out" >&2
            exit 1
            ;;
    esac

    # (c) Negative control: failing example under examples/ exits non-zero.
    printf 'FAIL_ME\n' > "$fake_root/examples/bad.ruchy"
    if out=$(BOOK_CORPUS_ROOT="$fake_root" RUCHY_BIN="$fake_bin" bash "$SCRIPT_DIR/book-corpus.sh" 2>/dev/null); then
        echo "SELF-TEST FAIL: failing example did not fail: $out" >&2
        exit 1
    fi
    case "$out" in
        *"fail=1"*) ;;
        *)
            echo "SELF-TEST FAIL: failing example summary missing fail=1: $out" >&2
            exit 1
            ;;
    esac
    rm -f "$fake_root/examples/bad.ruchy"

    # (d) Anti-vacuity: valid examples/wasm (yaml-only) with zero .ruchy corpus files under
    # isolated parent must fail via book-corpus.sh's own zero-files guard.
    empty_root="$st_tmp/isolated/empty-repo"
    mkdir -p "$empty_root/examples/wasm"
    printf 'k: 1\n' > "$empty_root/examples/wasm/base.yaml"
    printf '= base.yaml 1\nv2.yaml 2\n' > "$empty_root/examples/wasm/variants.txt"
    if err_out=$(BOOK_CORPUS_ROOT="$empty_root" RUCHY_BIN="$fake_bin" bash "$SCRIPT_DIR/book-corpus.sh" 2>&1); then
        echo "SELF-TEST FAIL: empty corpus did not fail: $err_out" >&2
        exit 1
    fi
    case "$err_out" in
        *"FAIL book-corpus: zero corpus files found"*) ;;
        *)
            echo "SELF-TEST FAIL: empty corpus failed for wrong reason: $err_out" >&2
            exit 1
            ;;
    esac

    # (e) Unknown argument exits 2.
    rc=0
    bash "$SCRIPT_DIR/book-corpus.sh" --bogus-flag >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 2 ]; then
        echo "SELF-TEST FAIL: unknown flag exited $rc, expected 2" >&2
        exit 1
    fi

    echo "SELF-TEST OK: book-corpus.sh self-test passed"
    exit 0
}

case ${1:-run} in
    --dry-run) dry_run ;;
    --self-test) self_test ;;
    run) full_run ;;
    *) usage; exit 2 ;;
esac
