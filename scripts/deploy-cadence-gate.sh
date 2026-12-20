#!/usr/bin/env bash
# Enforce deploy cadence: AT MOST one deploy/release per 24 hours (86,400 seconds).
# Keys on crates.io's actual newest published `created_at` (fails closed on network error)
# and ignores SOURCE_DATE_EPOCH outside explicit --self-test / --now-ts.
#
# Usage:
#   bash scripts/deploy-cadence-gate.sh [--min-interval <seconds>] [--last-ts <epoch>] [--now-ts <epoch>]
#   bash scripts/deploy-cadence-gate.sh --self-test

set -euo pipefail

MIN_INTERVAL=86400
LAST_TS=""
NOW_TS=""

usage() {
    echo "usage: bash scripts/deploy-cadence-gate.sh [--min-interval <sec>] [--last-ts <epoch>] [--now-ts <epoch>] | --self-test" >&2
}

is_uint() {
    case "$1" in
        ''|*[!0-9]*) return 1 ;;
        *) return 0 ;;
    esac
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

latest_crates_io_ts() {
    local json iso ts
    json=$(curl -fsSL -A "ruchy-deploy-cadence/5.0" "https://crates.io/api/v1/crates/ruchy/versions?per_page=1" 2>/dev/null) || {
        echo "FAIL deploy-cadence: cannot query crates.io (fail-closed)" >&2
        return 1
    }
    iso=$(printf "%s\n" "$json" | awk '
        match($0, /"created_at":"[^"]+"/) {
            s = substr($0, RSTART + 14, RLENGTH - 15)
            print s
            exit
        }
    ')
    if [ -z "$iso" ]; then
        echo "FAIL deploy-cadence: missing created_at in crates.io response" >&2
        return 1
    fi
    ts=$(date -u -d "$iso" +%s 2>/dev/null || true)
    if ! is_uint "$ts"; then
        echo "FAIL deploy-cadence: cannot parse created_at=$iso" >&2
        return 1
    fi
    echo "$ts"
}

self_test() {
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
    echo "SELF-TEST OK: deploy-cadence-gate assertions passed (6/6)"
    return 0
}

main() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --self-test) self_test; exit $? ;;
            --min-interval) MIN_INTERVAL="${2:-}"; shift 2 ;;
            --last-ts) LAST_TS="${2:-}"; shift 2 ;;
            --now-ts) NOW_TS="${2:-}"; shift 2 ;;
            *) usage; exit 2 ;;
        esac
    done

    if [ -z "$LAST_TS" ]; then
        LAST_TS=$(latest_crates_io_ts)
    fi
    if [ -z "$NOW_TS" ]; then
        NOW_TS=$(date -u +%s) # bashrs disable-line=DET002 (real wall-clock cadence gate; must not be spoofed via SOURCE_DATE_EPOCH)
    fi
    check_cadence "$MIN_INTERVAL" "$LAST_TS" "$NOW_TS"
}

main "$@"
