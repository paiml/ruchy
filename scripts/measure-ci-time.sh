#!/usr/bin/env bash
# How long CI takes, from GitHub's job records: the seconds of the longest job
# of a run, as the median (the lower of the middle two) over the last successful runs on `main`. Only jobs on
# GitHub-hosted machines count, and not the time a job waits for one. Needs
# `gh` with a token that reads.
#
#   scripts/measure-ci-time.sh OUT.tsv [RUNS]
set -euo pipefail

SELF_TEST_TMP=""

run_self_test() {
  local script_path
  script_path=$(realpath -- "$0")

  SELF_TEST_TMP=$(mktemp -d)
  trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

  mkdir -p "$SELF_TEST_TMP/bin"
  cat >"$SELF_TEST_TMP/bin/gh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
endpoint="${2:-}"
jq_expr="${4:-}"
mode="${GH_STUB_MODE:-even}"

case "$endpoint" in
  *"/actions/workflows/ci.yml/runs"*)
    case "$mode" in
      even)
        json='{"workflow_runs":[{"id":101},{"id":102},{"id":103},{"id":104}]}'
        ;;
      odd)
        json='{"workflow_runs":[{"id":201},{"id":202},{"id":203}]}'
        ;;
      empty)
        json='{"workflow_runs":[]}'
        ;;
      no-hosted)
        json='{"workflow_runs":[{"id":301}]}'
        ;;
      *)
        echo "stub gh: unknown mode $mode" >&2
        exit 2
        ;;
    esac
    ;;
  *"/actions/runs/101/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:02:00Z"},{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:00:10Z"},{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:00:10Z"},{"conclusion":"failure","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:08:20Z"},{"conclusion":"success","labels":["macos-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:10:00Z"}]}'
    ;;
  *"/actions/runs/102/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-24.04"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:00:30Z"},{"conclusion":"success","labels":["self-hosted"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:08:20Z"}]}'
    ;;
  *"/actions/runs/103/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:01:30Z"}]}'
    ;;
  *"/actions/runs/104/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-22.04"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:01:00Z"},{"conclusion":"cancelled","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:08:20Z"}]}'
    ;;
  *"/actions/runs/201/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:00:40Z"}]}'
    ;;
  *"/actions/runs/202/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:00:10Z"}]}'
    ;;
  *"/actions/runs/203/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:00:25Z"}]}'
    ;;
  *"/actions/runs/301/jobs"*)
    json='{"jobs":[{"conclusion":"success","labels":["self-hosted"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:01:00Z"},{"conclusion":"failure","labels":["ubuntu-latest"],"started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:02:00Z"}]}'
    ;;
  *)
    echo "stub gh: unexpected endpoint $endpoint" >&2
    exit 2
    ;;
esac

printf '%s\n' "$json" | jq -r "$jq_expr"
STUB
  chmod +x "$SELF_TEST_TMP/bin/gh"

  local expected_even expected_odd stdout_val file_val rc err_val
  expected_even=$(printf 'github\tlongest-ci-job-seconds\t60')
  expected_odd=$(printf 'github\tlongest-ci-job-seconds\t25')

  # (a) Positive control: even count (120, 30, 90, 60 -> lower-middle median 60)
  stdout_val=$(PATH="$SELF_TEST_TMP/bin:$PATH" GH_STUB_MODE=even bash "$script_path" "$SELF_TEST_TMP/even.tsv" 4)
  file_val=$(cat "$SELF_TEST_TMP/even.tsv")
  if [ "$stdout_val" != "$expected_even" ] || [ "$file_val" != "$expected_even" ]; then
    echo "FAIL: even median mismatch: stdout=[$stdout_val] file=[$file_val]" >&2
    exit 1
  fi

  # (b) Positive control: odd count (40, 10, 25 -> median 25)
  stdout_val=$(PATH="$SELF_TEST_TMP/bin:$PATH" GH_STUB_MODE=odd bash "$script_path" "$SELF_TEST_TMP/odd.tsv" 3)
  file_val=$(cat "$SELF_TEST_TMP/odd.tsv")
  if [ "$stdout_val" != "$expected_odd" ] || [ "$file_val" != "$expected_odd" ]; then
    echo "FAIL: odd median mismatch: stdout=[$stdout_val] file=[$file_val]" >&2
    exit 1
  fi

  # (c) Negative control / anti-vacuity: empty successful runs
  rc=0
  PATH="$SELF_TEST_TMP/bin:$PATH" GH_STUB_MODE=empty bash "$script_path" "$SELF_TEST_TMP/empty.tsv" 4 >"$SELF_TEST_TMP/c.out" 2>"$SELF_TEST_TMP/c.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/c.err")
  if [ "$rc" -eq 0 ] || [[ "$err_val" != *"no successful run on main"* ]]; then
    echo "FAIL: empty runs negative control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # (d) Negative control: run with zero hosted ubuntu-* jobs
  rc=0
  PATH="$SELF_TEST_TMP/bin:$PATH" GH_STUB_MODE=no-hosted bash "$script_path" "$SELF_TEST_TMP/nohosted.tsv" 1 >"$SELF_TEST_TMP/d.out" 2>"$SELF_TEST_TMP/d.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/d.err")
  if [ "$rc" -eq 0 ] || [[ "$err_val" != *"no hosted job"* ]]; then
    echo "FAIL: no-hosted-job negative control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # (e) Negative control: missing OUT.tsv argument
  rc=0
  PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" >"$SELF_TEST_TMP/e.out" 2>"$SELF_TEST_TMP/e.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/e.err")
  if [ "$rc" -eq 0 ] || [[ "$err_val" != *"usage: scripts/measure-ci-time.sh"* ]]; then
    echo "FAIL: missing OUT.tsv negative control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  echo "SELF-TEST OK: measure-ci-time.sh self-test passed"
  exit 0
}

if [ "${1:-}" = "--self-test" ]; then
  run_self_test
fi

OUT=$(realpath -m -- "${1:?usage: scripts/measure-ci-time.sh OUT.tsv [RUNS]}")
RUNS=${2:-10}
REPO=${GITHUB_REPOSITORY:-paiml/ruchy}

ids=$(gh api "repos/$REPO/actions/workflows/ci.yml/runs?branch=main&event=push&status=success&per_page=$RUNS" \
  --jq '.workflow_runs[].id')
test -n "$ids" || { echo "measure-ci-time: no successful run on main" >&2; exit 1; }
for id in $ids; do
  gh api "repos/$REPO/actions/runs/$id/jobs?per_page=100" --jq '
    [.jobs[] | select(.conclusion == "success" and (.labels | any(startswith("ubuntu-"))))
     | (.completed_at | fromdate) - (.started_at | fromdate)] | max // error("no hosted job")'
done | sort -n | awk '{ v[NR] = $1 } END { if (!NR) exit 1; printf "github\tlongest-ci-job-seconds\t%d\n", v[int((NR + 1) / 2)] }' >"$OUT"
cat "$OUT"
