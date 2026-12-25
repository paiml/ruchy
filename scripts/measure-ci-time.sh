#!/usr/bin/env bash
# How long CI takes, from GitHub's job records: the seconds of the longest job
# of a run, as the median (the lower of the middle two) over the last successful runs on `main`. Only jobs on
# GitHub-hosted machines count, and not the time a job waits for one. Needs
# `gh` with a token that reads.
#
#   scripts/measure-ci-time.sh OUT.tsv [RUNS]
set -euo pipefail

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
