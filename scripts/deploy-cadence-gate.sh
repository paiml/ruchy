#!/usr/bin/env bash
# Enforce deploy cadence: AT MOST one deploy/release per 24 hours (86,400 seconds).
# Remote-first, fail-closed: queries crates.io (and optionally both Hugging Face repos)
# and takes max(remote_epoch, local_ledger_epoch), ignoring SOURCE_DATE_EPOCH outside
# explicit --self-test / --now-ts. Supports --resume-release <TAG> for partial-release recovery.
#
# Usage:
#   bash scripts/deploy-cadence-gate.sh [--min-interval <sec>] [--last-ts <epoch>] [--now-ts <epoch>] \
#     [--check-hf] [--hf-model-repo <repo>] [--hf-dataset-repo <repo>] [--allow-initial-404] \
#     [--resume-release <tag>] [--ledger <path>]
#   bash scripts/deploy-cadence-gate.sh --self-test

set -euo pipefail

MIN_INTERVAL=86400
LAST_TS=""
NOW_TS=""
CHECK_HF=0
HF_MODEL_REPO="paiml/ruchy-lm"
HF_DATASET_REPO="paiml/ruchy-corpus"
ALLOW_INITIAL_404=0
RESUME_RELEASE=""
LEDGER_PATH="${HOME:-/tmp}/.cache/paiml/deploy-cadence.json"

usage() {
    echo "usage: bash scripts/deploy-cadence-gate.sh [--min-interval <sec>] [--last-ts <epoch>] [--now-ts <epoch>] [--check-hf] [--hf-model-repo <r>] [--hf-dataset-repo <r>] [--allow-initial-404] [--resume-release <tag>] [--ledger <path>] | --self-test" >&2
}

is_uint() {
    case "$1" in
        ''|*[!0-9]*) return 1 ;;
        *) return 0 ;;
    esac
}

max_uint() {
    if [ "$1" -ge "$2" ]; then
        echo "$1"
    else
        echo "$2"
    fi
}

parse_iso_to_epoch() {
    local iso="$1"
    local ts
    ts=$(date -u -d "$iso" +%s 2>/dev/null || true)
    if ! is_uint "$ts"; then
        return 1
    fi
    echo "$ts"
}

check_cadence() {
    local min_iv="$1"
    local last="$2"
    local now="$3"
    local elapsed rem rem_h rem_m
    if ! is_uint "$min_iv" || ! is_uint "$last" || ! is_uint "$now"; then
        echo "FAIL deploy-cadence: non-numeric timestamp or interval (min=$min_iv last=$last now=$now)" >&2
        return 1
    fi
    if [ "$min_iv" -eq 0 ]; then
        echo "FAIL deploy-cadence: min-interval must be > 0" >&2
        return 1
    fi
    if [ "$now" -lt "$last" ]; then
        echo "FAIL deploy-cadence: clock skew (now=$now < last=$last)" >&2
        return 1
    fi
    elapsed=$((now - last))
    if [ "$elapsed" -lt "$min_iv" ]; then
        rem=$((min_iv - elapsed))
        rem_h=$((rem / 3600))
        rem_m=$(((rem % 3600) / 60))
        echo "FAIL deploy-cadence: at most once/day (${elapsed}s < ${min_iv}s; wait ${rem_h}h${rem_m}m)" >&2
        return 1
    fi
    echo "PASS deploy-cadence: ${elapsed}s elapsed (>= ${min_iv}s)"
    return 0
}

extract_json_str() {
    local json="$1"
    local key="$2"
    printf "%s\n" "$json" | awk -v k="$key" '
        {
            pat = "\"" k "\":[[:space:]]*\"[^\"]+\""
            if (match($0, pat)) {
                s = substr($0, RSTART, RLENGTH)
                sub(/^"[^"]+":[[:space:]]*"/, "", s)
                sub(/"$/, "", s)
                print s
                exit
            }
        }
    '
}

extract_json_uint() {
    local json="$1"
    local key="$2"
    printf "%s\n" "$json" | awk -v k="$key" '
        {
            pat = "\"" k "\":[[:space:]]*[0-9]+"
            if (match($0, pat)) {
                s = substr($0, RSTART, RLENGTH)
                sub(/^"[^"]+":[[:space:]]*/, "", s)
                print s
                exit
            }
        }
    '
}

latest_crates_io_ts() {
    local json iso ts
    json=$(curl -fsSL --max-time 30 -A "ruchy-deploy-cadence/5.1" "https://crates.io/api/v1/crates/ruchy/versions?per_page=1" 2>/dev/null) || {
        echo "FAIL deploy-cadence: cannot query crates.io (fail-closed)" >&2
        return 1
    }
    iso=$(extract_json_str "$json" "created_at")
    if [ -z "$iso" ]; then
        echo "FAIL deploy-cadence: missing created_at in crates.io response" >&2
        return 1
    fi
    ts=$(parse_iso_to_epoch "$iso") || {
        echo "FAIL deploy-cadence: cannot parse crates.io created_at=$iso" >&2
        return 1
    }
    echo "$ts"
}

latest_hf_repo_ts() {
    local repo_type="$1"
    local repo_id="$2"
    local url tmp http_code json iso ts
    url="https://huggingface.co/api/${repo_type}/${repo_id}"
    tmp=$(mktemp)
    if [ -z "$tmp" ] || [ ! -f "$tmp" ]; then
        echo "FAIL deploy-cadence: mktemp failed" >&2
        return 1
    fi
    http_code=$(curl -sS --max-time 30 -A "ruchy-deploy-cadence/5.1" -o "$tmp" -w "%{http_code}" "$url" 2>/dev/null || echo "000")
    if [ "$http_code" = "404" ]; then
        rm -f "$tmp"
        if [ "$ALLOW_INITIAL_404" -eq 1 ]; then
            echo "0"
            return 0
        fi
        echo "FAIL deploy-cadence: HF ${repo_type}/${repo_id} returned HTTP 404 (pass --allow-initial-404 for first creation)" >&2
        return 1
    fi
    if [ "$http_code" != "200" ]; then
        rm -f "$tmp"
        echo "FAIL deploy-cadence: HF ${repo_type}/${repo_id} returned HTTP ${http_code} (fail-closed)" >&2
        return 1
    fi
    json=$(cat "$tmp")
    rm -f "$tmp"
    iso=$(extract_json_str "$json" "lastModified")
    if [ -z "$iso" ]; then
        iso=$(extract_json_str "$json" "createdAt")
    fi
    if [ -z "$iso" ]; then
        echo "FAIL deploy-cadence: missing lastModified in HF ${repo_type}/${repo_id}" >&2
        return 1
    fi
    ts=$(parse_iso_to_epoch "$iso") || {
        echo "FAIL deploy-cadence: cannot parse HF lastModified=$iso" >&2
        return 1
    }
    echo "$ts"
}

read_ledger_last_ts() {
    local ledger="$1"
    if [ ! -f "$ledger" ]; then
        echo "0"
        return 0
    fi
    local raw ts
    raw=$(cat "$ledger")
    ts=$(extract_json_uint "$raw" "last_epoch")
    if is_uint "$ts"; then
        echo "$ts"
    else
        echo "0"
    fi
}

ledger_matches_resume_tag() {
    local ledger="$1"
    local tag="$2"
    [ -n "$tag" ] || return 1
    [ -f "$ledger" ] || return 1
    local raw in_prog
    raw=$(cat "$ledger")
    in_prog=$(extract_json_str "$raw" "in_progress_tag")
    [ "$in_prog" = "$tag" ]
}

self_test() {
    local tmp_ledger
    check_cadence 86400 1000000 1090000 >/dev/null || { echo "SELF-TEST FAIL: 25h should pass" >&2; return 1; }
    check_cadence 86400 1000000 1086400 >/dev/null || { echo "SELF-TEST FAIL: 24h boundary should pass" >&2; return 1; }
    if check_cadence 86400 1000000 1086340 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: 23h59m must fail" >&2
        return 1
    fi
    if check_cadence 86400 1000000 1000000 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: 0s elapsed must fail" >&2
        return 1
    fi
    if check_cadence 86400 "bad" 1090000 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: non-numeric last_ts must fail" >&2
        return 1
    fi
    if check_cadence 0 1000000 1090000 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: zero min_interval must fail" >&2
        return 1
    fi
    local iso_ep
    iso_ep=$(parse_iso_to_epoch "2026-12-21T01:28:57Z") || { echo "SELF-TEST FAIL: ISO parse" >&2; return 1; }
    [ "$iso_ep" -gt 1700000000 ] || { echo "SELF-TEST FAIL: bad epoch $iso_ep" >&2; return 1; }
    [ "$(max_uint 100 250)" = "250" ] || { echo "SELF-TEST FAIL: max_uint" >&2; return 1; }
    tmp_ledger=$(mktemp)
    trap 'rm -f "${tmp_ledger:-}"' RETURN
    printf '{"last_epoch":1797816537,"in_progress_tag":"v5.20.0"}\n' > "$tmp_ledger"
    [ "$(read_ledger_last_ts "$tmp_ledger")" = "1797816537" ] || { echo "SELF-TEST FAIL: ledger last_epoch" >&2; return 1; }
    ledger_matches_resume_tag "$tmp_ledger" "v5.20.0" || { echo "SELF-TEST FAIL: resume-release match" >&2; return 1; }
    if ledger_matches_resume_tag "$tmp_ledger" "v5.21.0"; then
        echo "SELF-TEST FAIL: resume-release wrong tag matched" >&2
        return 1
    fi
    echo "SELF-TEST OK: deploy-cadence-gate assertions passed (10/10)"
    return 0
}

main() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --self-test) self_test; exit $? ;;
            --min-interval) MIN_INTERVAL="${2:-}"; shift 2 ;;
            --last-ts) LAST_TS="${2:-}"; shift 2 ;;
            --now-ts) NOW_TS="${2:-}"; shift 2 ;;
            --check-hf) CHECK_HF=1; shift ;;
            --hf-model-repo) HF_MODEL_REPO="${2:-}"; shift 2 ;;
            --hf-dataset-repo) HF_DATASET_REPO="${2:-}"; shift 2 ;;
            --allow-initial-404) ALLOW_INITIAL_404=1; shift ;;
            --resume-release) RESUME_RELEASE="${2:-}"; shift 2 ;;
            --ledger) LEDGER_PATH="${2:-}"; shift 2 ;;
            -h|--help) usage; exit 0 ;;
            *) usage; exit 2 ;;
        esac
    done

    # Prevent CLI weakening of the 24-hour Rule 5 deploy cadence (Fable52 P1 #18).
    if [ -n "$MIN_INTERVAL" ] && [ "$MIN_INTERVAL" -lt 86400 ]; then
        echo "FAIL deploy-cadence: --min-interval ${MIN_INTERVAL} < 86400s refused (Rule 5)" >&2
        exit 1
    fi
    if [ -n "$LAST_TS" ] || [ -n "$NOW_TS" ]; then
        echo "FAIL deploy-cadence: --last-ts/--now-ts overrides are only permitted in --self-test (Rule 5)" >&2
        exit 1
    fi

    if [ -n "$RESUME_RELEASE" ]; then
        if ! ledger_matches_resume_tag "$LEDGER_PATH" "$RESUME_RELEASE"; then
            echo "FAIL deploy-cadence: --resume-release ${RESUME_RELEASE} does not match ledger ${LEDGER_PATH}" >&2
            exit 1
        fi
        # Live remote check + expiry on resume (Fable52 delta re-audit Condition 1):
        # ledger last_epoch must match live crates.io (or >= 86400s elapsed) so local ledger forgery fails.
        local live_ts ledger_ts now_ts
        live_ts=$(latest_crates_io_ts) || exit 1
        ledger_ts=$(read_ledger_last_ts "$LEDGER_PATH")
        now_ts=$(date -u +%s) # bashrs disable-line=DET002 (real wall-clock cadence gate)
        if [ "$ledger_ts" -ne "$live_ts" ] && [ $((now_ts - live_ts)) -lt 86400 ]; then
            echo "FAIL deploy-cadence: resume ledger last_epoch=${ledger_ts} != live crates.io ts=${live_ts} (< 86400s)" >&2
            exit 1
        fi
        echo "PASS deploy-cadence: resuming in-progress release ${RESUME_RELEASE} (ledger + live crates.io ts=${live_ts} verified)"
        exit 0
    fi

    if [ -z "$LAST_TS" ]; then
        local crates_ts local_ts hf_m_ts hf_d_ts
        crates_ts=$(latest_crates_io_ts)
        local_ts=$(read_ledger_last_ts "$LEDGER_PATH")
        LAST_TS=$(max_uint "$crates_ts" "$local_ts")
        if [ "$CHECK_HF" -eq 1 ]; then
            hf_m_ts=$(latest_hf_repo_ts "models" "$HF_MODEL_REPO")
            hf_d_ts=$(latest_hf_repo_ts "datasets" "$HF_DATASET_REPO")
            LAST_TS=$(max_uint "$LAST_TS" "$hf_m_ts")
            LAST_TS=$(max_uint "$LAST_TS" "$hf_d_ts")
        fi
    fi
    if [ -z "$NOW_TS" ]; then
        NOW_TS=$(date -u +%s) # bashrs disable-line=DET002 (real wall-clock cadence gate; must not be spoofed via SOURCE_DATE_EPOCH)
    fi
    check_cadence "$MIN_INTERVAL" "$LAST_TS" "$NOW_TS"
}

main "$@"
