#!/usr/bin/env bash
# binary_snapshot_fresh.sh — is evidence/binary/snapshot.jsonl what scripts/binary_snapshot.sh writes today?
# Regenerates the snapshot and compares it with the committed one. git_sha (names the parent of the
# commit that adds the file) and binary_sha256 (follows the floating stable toolchain) are excluded.
#   bash scripts/binary_snapshot_fresh.sh              # regenerate (builds), compare with the committed file
#   bash scripts/binary_snapshot_fresh.sh A.jsonl B.jsonl   # compare two files, no build (stub rows)
# Exit 1: 0 rows on either side, invalid JSON, or a differing row (the diff is printed).
set -euo pipefail
export LC_ALL=C

SELF_TEST_TMP=""

run_self_test() {
    local script_path rc out_val
    script_path="$(realpath -- "$0")"

    SELF_TEST_TMP="$(mktemp -d)"
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    printf '%s\n' '{"schema":"binary-snapshot/v1","name":"ruchy","git_sha":"1111111","binary_sha256":"aaaa","help_sha256":"h1"}' > "$SELF_TEST_TMP/a.jsonl"
    printf '%s\n' '{"schema":"binary-snapshot/v1","name":"ruchy","git_sha":"2222222","binary_sha256":"bbbb","help_sha256":"h1"}' > "$SELF_TEST_TMP/b_same.jsonl"
    printf '%s\n' '{"schema":"binary-snapshot/v1","name":"ruchy","git_sha":"2222222","binary_sha256":"bbbb","help_sha256":"h2"}' > "$SELF_TEST_TMP/b_diff.jsonl"
    : > "$SELF_TEST_TMP/empty.jsonl"
    printf '%s\n' 'not valid json' > "$SELF_TEST_TMP/bad.jsonl"

    # 1. Positive control: differing git_sha and binary_sha256 still FRESH
    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/a.jsonl" "$SELF_TEST_TMP/b_same.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -ne 0 ] || [[ "$out_val" != *"FRESH: 1 row(s) equal"* ]]; then
        echo "FAIL: positive matching control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    # 2. Negative control: differing surface field -> STALE
    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/a.jsonl" "$SELF_TEST_TMP/b_diff.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"STALE"* ]]; then
        echo "FAIL: differing surface field control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    # 3. Negative control / anti-vacuity: empty file (0 rows) on either side
    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/empty.jsonl" "$SELF_TEST_TMP/a.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"0 rows on a side"* ]]; then
        echo "FAIL: empty committed side control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/a.jsonl" "$SELF_TEST_TMP/empty.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"0 rows on a side"* ]]; then
        echo "FAIL: empty regenerated side control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    # 4. Negative control: invalid JSON on either side
    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/bad.jsonl" "$SELF_TEST_TMP/a.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"FAIL: jq on committed side"* ]]; then
        echo "FAIL: invalid JSON committed side control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/a.jsonl" "$SELF_TEST_TMP/bad.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"FAIL: jq on regenerated side"* ]]; then
        echo "FAIL: invalid JSON regenerated side control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    # 5. Negative control: wrong arg count (1 arg and 3 args) -> exit 2 + usage:
    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/a.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -ne 2 ] || [[ "$out_val" != *"usage:"* ]]; then
        echo "FAIL: 1-arg usage control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    rc=0
    out_val="$(bash "$script_path" "$SELF_TEST_TMP/a.jsonl" "$SELF_TEST_TMP/b_same.jsonl" "$SELF_TEST_TMP/b_diff.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -ne 2 ] || [[ "$out_val" != *"usage:"* ]]; then
        echo "FAIL: 3-arg usage control failed: rc=$rc out=[$out_val]" >&2
        exit 1
    fi

    echo "SELF-TEST OK: binary_snapshot_fresh.sh self-test passed"
    exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
    run_self_test
fi

REPO_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
if [ "$#" -eq 2 ]; then
    a_src=$1; b_src=$2
elif [ "$#" -eq 0 ]; then
    a_src="$REPO_ROOT/evidence/binary/snapshot.jsonl"; b_src="$tmp/fresh.jsonl"
    bash "$REPO_ROOT/scripts/binary_snapshot.sh" "$b_src" || exit 1
else
    echo 'usage: binary_snapshot_fresh.sh [COMMITTED REGENERATED]' >&2; exit 2
fi
strip='del(.git_sha,.binary_sha256)'
jq -c "$strip" "$a_src" > "$tmp/a" || { echo "FAIL: jq on committed side"; exit 1; }
jq -c "$strip" "$b_src" > "$tmp/b" || { echo "FAIL: jq on regenerated side"; exit 1; }
na=$(wc -l < "$tmp/a"); nb=$(wc -l < "$tmp/b")
echo "rows: committed=$na regenerated=$nb"
if [ "$na" -lt 1 ] || [ "$nb" -lt 1 ]; then echo 'FAIL: 0 rows on a side, nothing measured'; exit 1; fi
diff "$tmp/a" "$tmp/b" || { echo 'STALE: regenerate with bash scripts/binary_snapshot.sh'; exit 1; }
echo "FRESH: $na row(s) equal"
