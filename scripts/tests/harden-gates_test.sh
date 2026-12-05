#!/usr/bin/env bash
# Hermetic regression tests for Track 3 hardened shell gates:
#   - scripts/release-policy.sh (unknown --only, receipts-at-tag without --tag, inline # --dry-run)
#   - scripts/book-corpus.sh (vacuous 0-file/missing examples, bad RUCHY_BIN, --self-test)
#   - scripts/dogfood-gates.sh (empty gate entry in array, --self-test)
set -uo pipefail

HERE=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(CDPATH='' cd -- "$HERE/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "${WORK:?}"' EXIT

PASS=0
FAIL=0

expect_fail() {
    local label="$1"
    shift
    local out rc=0
    out=$("$@" 2>&1) || rc=$?
    if [ "$rc" -ne 0 ]; then
        PASS=$((PASS + 1))
        printf 'ok   %s (exit %d)\n' "$label" "$rc"
    else
        FAIL=$((FAIL + 1))
        printf 'FAIL %s (exited 0, expected non-zero)\n' "$label"
        printf '%s\n' "$out" | sed 's/^/    | /'
    fi
}

expect_ok() {
    local label="$1"
    shift
    local out rc=0
    out=$("$@" 2>&1) || rc=$?
    if [ "$rc" -eq 0 ]; then
        PASS=$((PASS + 1))
        printf 'ok   %s\n' "$label"
    else
        FAIL=$((FAIL + 1))
        printf 'FAIL %s (exit %d, expected 0)\n' "$label" "$rc"
        printf '%s\n' "$out" | sed 's/^/    | /'
    fi
}

# 1. release-policy.sh fail-closed tests
expect_fail "release-policy refuses unknown --only gate" \
    bash "$ROOT/scripts/release-policy.sh" --only nonexistent-gate

expect_fail "release-policy refuses --only receipts-at-tag without --tag" \
    bash "$ROOT/scripts/release-policy.sh" --only receipts-at-tag

mkdir -p "$WORK/rp-inline-comment/.github/workflows"
cat > "$WORK/rp-inline-comment/.github/workflows/release.yml" <<'YAML'
name: Release
on: [push]
jobs:
  pub:
    runs-on: ubuntu-latest
    steps:
      - run: cargo publish # --dry-run
YAML
expect_fail "release-policy catches cargo publish followed by # --dry-run comment" \
    bash "$ROOT/scripts/release-policy.sh" --only no-publish-in-ci --gates-dir "$WORK/rp-inline-comment"

expect_ok "release-policy --self-test passes" \
    bash "$ROOT/scripts/release-policy.sh" --self-test

# 2. book-corpus.sh anti-vacuity and self-test
cat > "$WORK/stub-ruchy" <<'STUB'
#!/usr/bin/env bash
exit 0
STUB
chmod +x "$WORK/stub-ruchy"

mkdir -p "$WORK/bc-empty/scripts" "$WORK/bc-empty/examples"
cp "$ROOT/scripts/book-corpus.sh" "$WORK/bc-empty/scripts/book-corpus.sh"
expect_fail "book-corpus refuses empty examples/ directory" \
    env RUCHY_BIN="$WORK/stub-ruchy" bash "$WORK/bc-empty/scripts/book-corpus.sh"

mkdir -p "$WORK/bc-missing/scripts"
cp "$ROOT/scripts/book-corpus.sh" "$WORK/bc-missing/scripts/book-corpus.sh"
expect_fail "book-corpus refuses missing examples/ directory" \
    env RUCHY_BIN="$WORK/stub-ruchy" bash "$WORK/bc-missing/scripts/book-corpus.sh"

mkdir -p "$WORK/bc-badbin/scripts" "$WORK/bc-badbin/examples"
cp "$ROOT/scripts/book-corpus.sh" "$WORK/bc-badbin/scripts/book-corpus.sh"
expect_fail "book-corpus refuses non-executable RUCHY_BIN even with empty examples" \
    env RUCHY_BIN="$WORK/no-such-ruchy" bash "$WORK/bc-badbin/scripts/book-corpus.sh"

expect_ok "book-corpus --self-test passes" \
    bash "$ROOT/scripts/book-corpus.sh" --self-test

# 3. dogfood-gates.sh anti-vacuity and self-test
mkdir -p "$WORK/dg-empty-elem/scripts"
cat > "$WORK/dg-empty-elem/scripts/ok.sh" <<'SH'
#!/usr/bin/env bash
exit 0
SH
chmod +x "$WORK/dg-empty-elem/scripts/ok.sh"
cat > "$WORK/dg-empty-elem/Cargo.toml" <<'TOML'
[package.metadata.dogfood]
gates = ["scripts/ok.sh", ""]
TOML
expect_fail "dogfood-gates refuses empty string entry in gates array" \
    bash "$ROOT/scripts/dogfood-gates.sh" --manifest "$WORK/dg-empty-elem/Cargo.toml" --list

expect_ok "dogfood-gates --self-test passes" \
    bash "$ROOT/scripts/dogfood-gates.sh" --self-test

printf 'harden-gates_test: passed=%d failed=%d\n' "$PASS" "$FAIL"
[ "$FAIL" -eq 0 ]
