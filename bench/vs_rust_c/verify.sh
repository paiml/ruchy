#!/usr/bin/env bash
# FALSIFY-ZDEP-009 verification gate for bench/vs_rust_c/.
# Enforces:
#   1. Anti-vacuity (>= MIN_TRIPLETS valid triplets)
#   2. Zero baseline flag/source tampering (no unsafe/std::arch in bench.rs,
#      no SIMD intrinsics headers in bench.c)
#   3. Anti-clone pairwise Jaccard token-set similarity < 0.85 (pure awk)
#   4. 4-way output parity: ruchy run == ruchy build == rustc -C opt-level=3 == cc -O3
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
MIN_TRIPLETS="${MIN_TRIPLETS:-40}"
MAX_JACCARD="${MAX_JACCARD:-0.85}"

die() {
    printf 'FAIL: %s\n' "$1" >&2
    exit 1
}

check_tampering() {
    local suite_dir="$1"
    local dir
    local rs_file
    local c_file
    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        rs_file="${dir}/bench.rs"
        c_file="${dir}/bench.c"
        if grep -Eq '\bunsafe\b|std::arch' "${rs_file}"; then
            printf 'TAMPER: forbidden unsafe or std::arch in %s\n' "${rs_file}" >&2
            return 1
        fi
        if grep -Eq '#[[:space:]]*include[[:space:]]*<(immintrin|arm_neon|x86intrin|xmmintrin|emmintrin|pmmintrin|tmmintrin|smmintrin|nmmintrin|avxintrin|avx2intrin)\.h>' "${c_file}"; then
            printf 'TAMPER: forbidden SIMD intrinsic header in %s\n' "${c_file}" >&2
            return 1
        fi
    done
    return 0
}

check_jaccard() {
    local suite_dir="$1"
    local threshold="$2"
    local files=()
    local dir
    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        if [ -f "${dir}/bench.ruchy" ]; then
            files+=("${dir}/bench.ruchy")
        fi
    done
    if [ "${#files[@]}" -lt 2 ]; then
        printf 'JACCARD: need at least 2 bench.ruchy files (found %d)\n' "${#files[@]}" >&2
        return 1
    fi

    awk -v thresh="${threshold}" '
    function tokenize(line, fidx,    n, i, tok) {
        gsub(/[^A-Za-z0-9_]+/, " ", line)
        n = split(line, toks, " ")
        for (i = 1; i <= n; i++) {
            tok = toks[i]
            if (tok != "" && !((fidx SUBSEP tok) in has_tok)) {
                has_tok[fidx SUBSEP tok] = 1
                tok_count[fidx]++
                tok_list[fidx SUBSEP tok_count[fidx]] = tok
            }
        }
    }
    FNR == 1 {
        fnum++
        fname[fnum] = FILENAME
        tok_count[fnum] = 0
    }
    {
        tokenize($0, fnum)
    }
    END {
        max_j = 0.0
        max_a = ""
        max_b = ""
        failed = 0
        for (i = 1; i <= fnum; i++) {
            for (j = i + 1; j <= fnum; j++) {
                inter = 0
                for (k = 1; k <= tok_count[i]; k++) {
                    t = tok_list[i SUBSEP k]
                    if ((j SUBSEP t) in has_tok) {
                        inter++
                    }
                }
                uni = tok_count[i] + tok_count[j] - inter
                jac = (uni > 0) ? (inter / uni) : 1.0
                if (jac > max_j) {
                    max_j = jac
                    max_a = fname[i]
                    max_b = fname[j]
                }
                if (jac >= thresh + 0.0) {
                    printf("CLONE: Jaccard=%.4f >= %.2f between %s and %s\n", jac, thresh, fname[i], fname[j]) > "/dev/stderr"
                    failed = 1
                }
            }
        }
        printf("jaccard_max=%.4f pair=(%s, %s) files=%d\n", max_j, max_a, max_b, fnum)
        exit failed
    }
    ' "${files[@]}"
}

check_triplet_parity() {
    local dir="$1"
    local ruchy_bin="$2"
    local tmp_dir="$3"
    local name
    name="$(basename "${dir}")"
    local ruchy_src="${dir}/bench.ruchy"
    local rs_src="${dir}/bench.rs"
    local c_src="${dir}/bench.c"

    local out_run=""
    local out_build=""
    local out_rs=""
    local out_c=""

    local ruchy_exe="${tmp_dir}/${name}_ruchy"
    local rs_exe="${tmp_dir}/${name}_rs"
    local c_exe="${tmp_dir}/${name}_c"

    if [ -n "${ruchy_bin}" ]; then
        out_run="$("${ruchy_bin}" run "${ruchy_src}")"
        "${ruchy_bin}" build "${ruchy_src}" -o "${ruchy_exe}" >/dev/null
        out_build="$("${ruchy_exe}")"
    fi

    rustc -C opt-level=3 "${rs_src}" -o "${rs_exe}"
    out_rs="$("${rs_exe}")"

    cc -O3 -std=c11 "${c_src}" -lm -o "${c_exe}"
    out_c="$("${c_exe}")"

    if [ "${out_rs}" != "${out_c}" ]; then
        printf 'PARITY FAIL [%s]: rustc(%s) != cc(%s)\n' "${name}" "${out_rs}" "${out_c}" >&2
        return 1
    fi
    if [ -n "${ruchy_bin}" ]; then
        if [ "${out_run}" != "${out_build}" ]; then
            printf 'PARITY FAIL [%s]: ruchy run(%s) != ruchy build(%s)\n' "${name}" "${out_run}" "${out_build}" >&2
            return 1
        fi
        if [ "${out_run}" != "${out_rs}" ]; then
            printf 'PARITY FAIL [%s]: ruchy(%s) != rustc(%s)\n' "${name}" "${out_run}" "${out_rs}" >&2
            return 1
        fi
    fi
    return 0
}

verify_suite() {
    local suite_dir="$1"
    local ruchy_bin="$2"
    local min_count="$3"
    local count=0
    local dir

    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        if [ ! -f "${dir}/bench.ruchy" ] || [ ! -f "${dir}/bench.rs" ] || [ ! -f "${dir}/bench.c" ]; then
            printf 'INCOMPLETE: %s missing bench.{ruchy,rs,c}\n' "${dir}" >&2
            return 1
        fi
        count=$((count + 1))
    done

    if [ "${count}" -lt "${min_count}" ]; then
        printf 'VACUITY: found %d triplets, require >= %d\n' "${count}" "${min_count}" >&2
        return 1
    fi

    check_tampering "${suite_dir}"
    check_jaccard "${suite_dir}" "${MAX_JACCARD}"

    local tmp_dir
    tmp_dir="$(mktemp -d)"
    # shellcheck disable=SC2064
    trap "rm -rf '${tmp_dir}'" RETURN

    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        check_triplet_parity "${dir}" "${ruchy_bin}" "${tmp_dir}"
    done

    printf 'PASS: FALSIFY-ZDEP-009 verified %d triplets\n' "${count}"
    return 0
}

run_self_test() {
    local st_dir
    st_dir="$(mktemp -d)"
    # shellcheck disable=SC2064
    trap "rm -rf '${st_dir}'" EXIT

    # 1. Anti-vacuity: empty directory must fail
    mkdir -p "${st_dir}/empty"
    if verify_suite "${st_dir}/empty" "" 1 >/dev/null 2>&1; then
        die "self-test 1 failed: empty suite should fail anti-vacuity"
    fi

    # 2. Tampering: unsafe in bench.rs must fail
    mkdir -p "${st_dir}/tamper_rs/001_bad"
    printf 'def main : Int := 1\n' > "${st_dir}/tamper_rs/001_bad/bench.ruchy"
    printf 'fn main() { unsafe { println!("1"); } }\n' > "${st_dir}/tamper_rs/001_bad/bench.rs"
    printf '#include <stdio.h>\nint main(void){printf("1\\n");return 0;}\n' > "${st_dir}/tamper_rs/001_bad/bench.c"
    if check_tampering "${st_dir}/tamper_rs" >/dev/null 2>&1; then
        die "self-test 2 failed: unsafe in bench.rs should fail"
    fi

    # 3. Tampering: immintrin.h in bench.c must fail
    mkdir -p "${st_dir}/tamper_c/001_bad"
    printf 'def main : Int := 1\n' > "${st_dir}/tamper_c/001_bad/bench.ruchy"
    printf 'fn main() { println!("1"); }\n' > "${st_dir}/tamper_c/001_bad/bench.rs"
    printf '#include <immintrin.h>\nint main(void){return 0;}\n' > "${st_dir}/tamper_c/001_bad/bench.c"
    if check_tampering "${st_dir}/tamper_c" >/dev/null 2>&1; then
        die "self-test 3 failed: immintrin.h in bench.c should fail"
    fi

    # 4. Anti-clone: identical bench.ruchy files must fail Jaccard gate
    mkdir -p "${st_dir}/clone/001_a" "${st_dir}/clone/002_b"
    printf 'def main : Int :=\n  let x := 42\n  x + 1\n' > "${st_dir}/clone/001_a/bench.ruchy"
    printf 'def main : Int :=\n  let x := 42\n  x + 1\n' > "${st_dir}/clone/002_b/bench.ruchy"
    if check_jaccard "${st_dir}/clone" "${MAX_JACCARD}" >/dev/null 2>&1; then
        die "self-test 4 failed: clone pair should fail Jaccard gate"
    fi

    # 5. Output parity mismatch: divergent Rust vs C must fail
    mkdir -p "${st_dir}/mismatch/001_div" "${st_dir}/mismatch/tmp"
    printf 'def main : Int := 1\n' > "${st_dir}/mismatch/001_div/bench.ruchy"
    printf 'fn main() { println!("1"); }\n' > "${st_dir}/mismatch/001_div/bench.rs"
    printf '#include <stdio.h>\nint main(void){printf("2\\n");return 0;}\n' > "${st_dir}/mismatch/001_div/bench.c"
    if check_triplet_parity "${st_dir}/mismatch/001_div" "" "${st_dir}/mismatch/tmp" >/dev/null 2>&1; then
        die "self-test 5 failed: Rust/C output mismatch should fail"
    fi

    printf 'PASS: verify.sh --self-test (5/5 negative gates enforced)\n'
}

resolve_ruchy_bin() {
    if [ -n "${1:-}" ]; then
        printf '%s' "$1"
        return 0
    fi
    if [ -n "${RUCHY_BIN:-}" ]; then
        printf '%s' "${RUCHY_BIN}"
        return 0
    fi
    if [ -x "${REPO_ROOT}/target/release/ruchy" ]; then
        printf '%s' "${REPO_ROOT}/target/release/ruchy"
        return 0
    fi
    if [ -x "${REPO_ROOT}/target/debug/ruchy" ]; then
        printf '%s' "${REPO_ROOT}/target/debug/ruchy"
        return 0
    fi
    if command -v ruchy >/dev/null 2>&1; then
        command -v ruchy
        return 0
    fi
    die "ruchy binary not found; pass path as argument or set RUCHY_BIN"
}

main() {
    if [ "${1:-}" = "--self-test" ]; then
        run_self_test
        exit 0
    fi
    local ruchy_bin
    ruchy_bin="$(resolve_ruchy_bin "${1:-}")"
    [ -x "${ruchy_bin}" ] || die "ruchy binary not executable: ${ruchy_bin}"
    verify_suite "${SCRIPT_DIR}" "${ruchy_bin}" "${MIN_TRIPLETS}"
}

main "$@"
