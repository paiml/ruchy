#!/bin/bash
# Record build/test/lint metrics for O(1) pre-commit validation
# Spec: docs/specifications/quick-test-build-O(1)-checking.md
# Pattern: Hash-based caching (similar to 27fea2ae)
set -euo pipefail

SELF_TEST_TMP=""

run_self_test() {
    local script_path
    script_path=$(realpath -- "$0")

    SELF_TEST_TMP=$(mktemp -d)
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    mkdir -p "$SELF_TEST_TMP/bin" "$SELF_TEST_TMP/work/.pmat-metrics"

    cat >"$SELF_TEST_TMP/bin/cargo" <<EOF
#!/usr/bin/env bash
set -euo pipefail
if [ "\$*" != "test --lib --no-run" ]; then
    echo "stub cargo: unexpected args: \$*" >&2
    exit 99
fi
printf '%s\n' "\$*" >"$SELF_TEST_TMP/cargo.invoked"
echo "running 42 tests"
EOF
    chmod +x "$SELF_TEST_TMP/bin/cargo"

    cat >"$SELF_TEST_TMP/bin/pmat" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
exit 1
STUB
    chmod +x "$SELF_TEST_TMP/bin/pmat"

    local now_us start_ms dur_ms rc err_val

    # (a) Positive control: lint (assert real elapsed duration_ms >= 400ms)
    now_us=${EPOCHREALTIME/[.,]/}
    start_ms=$(( ${now_us%???} - 500 ))
    printf '%s\n' "$start_ms" >"$SELF_TEST_TMP/work/.pmat-metrics/lint.start"
    (
        cd "$SELF_TEST_TMP/work" || exit 1
        PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" lint >/dev/null
    )
    if [ ! -f "$SELF_TEST_TMP/work/.pmat-metrics/lint.result" ]; then
        echo "FAIL: lint.result not created" >&2
        exit 1
    fi
    if ! grep -Fq '"passed": true' "$SELF_TEST_TMP/work/.pmat-metrics/lint.result"; then
        echo "FAIL: lint.result missing passed: true" >&2
        exit 1
    fi
    dur_ms=$(sed -n 's/.*"duration_ms": "\([0-9][0-9]*\)".*/\1/p' "$SELF_TEST_TMP/work/.pmat-metrics/lint.result")
    if [ -z "$dur_ms" ] || [ "$dur_ms" -lt 400 ] || [ "$dur_ms" -ge 60000 ]; then
        echo "FAIL: lint.result duration_ms out of expected range [400,60000): [$dur_ms]" >&2
        exit 1
    fi

    # (b) Positive control: test-fast verifies exact cargo args, elapsed duration_ms, and tests=42
    now_us=${EPOCHREALTIME/[.,]/}
    start_ms=$(( ${now_us%???} - 500 ))
    printf '%s\n' "$start_ms" >"$SELF_TEST_TMP/work/.pmat-metrics/test-fast.start"
    (
        cd "$SELF_TEST_TMP/work" || exit 1
        PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" test-fast >/dev/null
    )
    if [ ! -f "$SELF_TEST_TMP/work/.pmat-metrics/test-fast.result" ]; then
        echo "FAIL: test-fast.result not created" >&2
        exit 1
    fi
    if [ ! -f "$SELF_TEST_TMP/cargo.invoked" ] || [ "$(cat "$SELF_TEST_TMP/cargo.invoked")" != "test --lib --no-run" ]; then
        echo "FAIL: test-fast did not invoke cargo test --lib --no-run" >&2
        exit 1
    fi
    if ! grep -Fq '"tests": "42"' "$SELF_TEST_TMP/work/.pmat-metrics/test-fast.result"; then
        echo "FAIL: test-fast.result missing tests: 42" >&2
        exit 1
    fi
    dur_ms=$(sed -n 's/.*"duration_ms": "\([0-9][0-9]*\)".*/\1/p' "$SELF_TEST_TMP/work/.pmat-metrics/test-fast.result")
    if [ -z "$dur_ms" ] || [ "$dur_ms" -lt 400 ] || [ "$dur_ms" -ge 60000 ]; then
        echo "FAIL: test-fast.result duration_ms out of expected range [400,60000): [$dur_ms]" >&2
        exit 1
    fi

    # (c) Negative control: missing metric name
    rc=0
    (
        cd "$SELF_TEST_TMP/work" || exit 1
        PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path"
    ) >"$SELF_TEST_TMP/c.out" 2>"$SELF_TEST_TMP/c.err" || rc=$?
    err_val=$(cat "$SELF_TEST_TMP/c.err")
    if [ "$rc" -eq 0 ] || [[ "$err_val" != *"Usage:"* ]]; then
        echo "FAIL: missing metric name negative control failed: rc=$rc stderr=[$err_val]" >&2
        exit 1
    fi

    # (d) Negative control: path traversal ../evil and foo/bar
    for bad_name in "../evil" "foo/bar"; do
        rc=0
        (
            cd "$SELF_TEST_TMP/work" || exit 1
            PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" "$bad_name"
        ) >"$SELF_TEST_TMP/d.out" 2>"$SELF_TEST_TMP/d.err" || rc=$?
        err_val=$(cat "$SELF_TEST_TMP/d.err")
        if [ "$rc" -eq 0 ] || [[ "$err_val" != *"Invalid METRIC_NAME"* ]]; then
            echo "FAIL: path traversal ($bad_name) negative control failed: rc=$rc stderr=[$err_val]" >&2
            exit 1
        fi
    done

    # (e) Negative control: missing .start file exits 0 with warning and creates no .result
    rm -f "$SELF_TEST_TMP/work/.pmat-metrics/lint.start" "$SELF_TEST_TMP/work/.pmat-metrics/lint.result"
    rc=0
    (
        cd "$SELF_TEST_TMP/work" || exit 1
        PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" lint
    ) >"$SELF_TEST_TMP/e.out" 2>"$SELF_TEST_TMP/e.err" || rc=$?
    err_val=$(cat "$SELF_TEST_TMP/e.err")
    if [ "$rc" -ne 0 ] || [[ "$err_val" != *"Warning: No start time found"* ]] || [ -e "$SELF_TEST_TMP/work/.pmat-metrics/lint.result" ]; then
        echo "FAIL: missing .start negative control failed: rc=$rc stderr=[$err_val]" >&2
        exit 1
    fi

    # (f) Negative control: unknown metric name exits non-zero and writes no .result
    printf '%s\n' "$start_ms" >"$SELF_TEST_TMP/work/.pmat-metrics/bogus.start"
    rc=0
    (
        cd "$SELF_TEST_TMP/work" || exit 1
        PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" bogus
    ) >"$SELF_TEST_TMP/f.out" 2>"$SELF_TEST_TMP/f.err" || rc=$?
    err_val=$(cat "$SELF_TEST_TMP/f.err")
    if [ "$rc" -eq 0 ] || [[ "$err_val" != *"Unknown metric: bogus"* ]] || [ -e "$SELF_TEST_TMP/work/.pmat-metrics/bogus.result" ]; then
        echo "FAIL: unknown metric negative control failed: rc=$rc stderr=[$err_val]" >&2
        exit 1
    fi

    echo "SELF-TEST OK: record-metric.sh self-test passed"
    exit 0
}

if [ "${1:-}" = "--self-test" ]; then
    run_self_test
fi

METRIC_NAME=${1:-}
METRICS_DIR=".pmat-metrics"

if [ -z "$METRIC_NAME" ]; then
    echo "Usage: $0 <metric-name>" >&2
    echo "Example: $0 lint" >&2
    exit 1
fi

# Validate paths don't contain traversal (satisfies SEC010)
if [[ "$METRICS_DIR" =~ \.\. ]] || [[ "$METRICS_DIR" == /* ]]; then
    echo "Error: Invalid METRICS_DIR path" >&2
    exit 1
fi
if [[ "$METRIC_NAME" =~ \.\. ]] || [[ "$METRIC_NAME" =~ / ]]; then
    echo "Error: Invalid METRIC_NAME (no slashes or ..)" >&2
    exit 1
fi

# Create metrics directory
mkdir -p "$METRICS_DIR"

# Calculate duration (from start time recorded by Makefile)
START_FILE="$METRICS_DIR/$METRIC_NAME.start"
if [ ! -f "$START_FILE" ]; then
    echo "Warning: No start time found for $METRIC_NAME" >&2
    exit 0
fi

START_MS="$(cat "$START_FILE")"
END_US=${EPOCHREALTIME/[.,]/}
END_MS=${END_US%???}
TZ=UTC printf -v NOW '%(%Y-%m-%dT%H:%M:%SZ)T' -1
DURATION_MS="$((END_MS - START_MS))"

# Capture result based on metric type
case "$METRIC_NAME" in
    lint)
        # Lint passed if we got here
        cat > "$METRICS_DIR/lint.result" <<EOF
{
  "duration_ms": "${DURATION_MS}",
  "passed": true,
  "timestamp": "${NOW}"
}
EOF
        ;;

    test-fast)
        # Count tests (rough estimate from cargo output)
        TESTS="$(cargo test --lib --no-run 2>&1 | grep -oP '\d+(?= tests)' | head -1 || echo "0")"
        cat > "$METRICS_DIR/test-fast.result" <<EOF
{
  "duration_ms": "${DURATION_MS}",
  "passed": true,
  "tests": "${TESTS}",
  "timestamp": "${NOW}"
}
EOF
        ;;

    coverage)
        # Extract coverage percentage (if available)
        COVERAGE_PCT="$(cargo llvm-cov report 2>/dev/null | grep -oP '\d+\.\d+(?=%)' | head -1 || echo "0.0")"
        cat > "$METRICS_DIR/coverage.result" <<EOF
{
  "duration_ms": "${DURATION_MS}",
  "coverage_pct": "${COVERAGE_PCT}",
  "timestamp": "${NOW}"
}
EOF
        ;;

    build-release)
        # Get binary size
        BINARY_SIZE="$(stat --format=%s target/release/pmat 2>/dev/null || echo "0")"
        cat > "$METRICS_DIR/build-release.result" <<EOF
{
  "duration_ms": "${DURATION_MS}",
  "binary_size": "${BINARY_SIZE}",
  "timestamp": "${NOW}"
}
EOF
        ;;

    deps-default)
        # Count dependencies
        DEPS_COUNT="$(cargo tree 2>/dev/null | wc -l)"
        cat > "$METRICS_DIR/deps-default.result" <<EOF
{
  "count": "${DEPS_COUNT}",
  "timestamp": "${NOW}"
}
EOF
        ;;

    *)
        echo "Unknown metric: $METRIC_NAME" >&2
        exit 1
        ;;
esac

# Compute hash for cache invalidation
pmat compute-metric-hash "$METRIC_NAME" > "$METRICS_DIR/$METRIC_NAME.hash" 2>/dev/null || {
    # Fallback: simple hash of Cargo.toml + Cargo.lock
    (cat server/Cargo.toml server/Cargo.lock 2>/dev/null || echo "") | sha256sum | cut -d' ' -f1 > "$METRICS_DIR/$METRIC_NAME.hash"
}

# Clean up start file
rm -f "$START_FILE"

echo "✅ Recorded $METRIC_NAME: ${DURATION_MS}ms"
