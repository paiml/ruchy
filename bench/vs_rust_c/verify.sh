#!/usr/bin/env bash
# FALSIFY-ZDEP-009 verification gate for bench/vs_rust_c/.
# Enforces:
#   1. Anti-vacuity (>= MIN_TRIPLETS valid unique-prefix triplets)
#   2. Zero baseline flag/source tampering across all .rs/.c/.h files
#   3. Anti-clone pairwise Jaccard token-set similarity < 0.85 (pure awk, comments stripped)
#   4. 4-way byte-for-byte non-empty output parity:
#      ruchy run == ruchy build [--prove] == rustc -C opt-level=3 == cc -O3 -std=c11 -ffp-contract=off -Wall -Wextra -Werror -lm
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
MIN_TRIPLETS="${MIN_TRIPLETS:-100}"
MAX_JACCARD="${MAX_JACCARD:-0.85}"
RUCHY_BUILD_PROVE="${RUCHY_BUILD_PROVE:-0}"

CLEANUP_DIRS=()
cleanup() {
    local d
    for d in "${CLEANUP_DIRS[@]+"${CLEANUP_DIRS[@]}"}"; do
        if [ -n "${d}" ] && [ -d "${d}" ]; then
            rm -rf -- "${d}"
        fi
    done
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

make_temp_dir() {
    REPLY="$(mktemp -d)"
    CLEANUP_DIRS+=("${REPLY}")
}

die() {
    printf 'FAIL: %s\n' "$1" >&2
    exit 1
}

validate_bounds() {
    local min_count="$1"
    local max_j="$2"
    case "${min_count}" in
        ''|*[!0-9]*)
            printf 'BOUNDS: MIN_TRIPLETS must be a positive integer (got %s)\n' "${min_count}" >&2
            return 1
            ;;
    esac
    if [ "${min_count}" -lt 1 ]; then
        printf 'BOUNDS: MIN_TRIPLETS must be >= 1 (got %s)\n' "${min_count}" >&2
        return 1
    fi
    if ! awk -v j="${max_j}" 'BEGIN { exit (j ~ /^([0-9]+(\.[0-9]+)?|\.[0-9]+)$/ && (j + 0.0) > 0.0 && (j + 0.0) <= 1.0) ? 0 : 1 }'; then
        printf 'BOUNDS: MAX_JACCARD must be in (0, 1] (got %s)\n' "${max_j}" >&2
        return 1
    fi
    return 0
}

check_tampering() {
    local suite_dir="$1"
    local dir
    local f
    local rs_pat='(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)|(std|core)[[:space:]]*::[[:space:]]*arch|include(_str|_bytes)?[[:space:]]*!|#\[[[:space:]]*path[[:space:]]*=|(^|[^A-Za-z0-9_])(global_|naked_)?asm[[:space:]]*!'
    local c_hdr_pat='^[[:space:]]*#[[:space:]]*include[[:space:]]*[<"]([^>"]*/)?(immintrin|x86intrin|xmmintrin|emmintrin|pmmintrin|tmmintrin|smmintrin|nmmintrin|avxintrin|avx2intrin|avx512[a-z0-9_]*intrin|fmaintrin|wmmintrin|bmiintrin|bmi2intrin|mmintrin|arm_neon|arm_sve|arm_acle|altivec|riscv_vector|wasm_simd128)\.h[>"]'
    local c_ind_pat='^[[:space:]]*#[[:space:]]*include[[:space:]]+[^<"]'
    local c_ext_pat='vector_size|__builtin_|(^|[^A-Za-z0-9_])(__asm__|__asm|asm)([^A-Za-z0-9_]|$)|#[[:space:]]*pragma[[:space:]]+(GCC|clang)[[:space:]]+target'

    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        if [ ! -f "${dir}/bench.rs" ] || [ ! -f "${dir}/bench.c" ]; then
            printf 'TAMPER: missing bench.rs or bench.c in %s\n' "${dir}" >&2
            return 1
        fi
        for f in "${dir}"/*.rs; do
            [ -f "${f}" ] || continue
            if grep -Eq "${rs_pat}" "${f}"; then
                printf 'TAMPER: forbidden Rust construct in %s\n' "${f}" >&2
                return 1
            fi
        done
        for f in "${dir}"/*.c "${dir}"/*.h; do
            [ -f "${f}" ] || continue
            if grep -Eq "${c_hdr_pat}" "${f}"; then
                printf 'TAMPER: forbidden SIMD intrinsic header in %s\n' "${f}" >&2
                return 1
            fi
            if grep -Eq "${c_ind_pat}" "${f}"; then
                printf 'TAMPER: macro-indirected #include in %s\n' "${f}" >&2
                return 1
            fi
            if grep -Eq "${c_ext_pat}" "${f}"; then
                printf 'TAMPER: forbidden C SIMD/asm/target directive in %s\n' "${f}" >&2
                return 1
            fi
        done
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
        if [ ! -f "${dir}/bench.ruchy" ]; then
            printf 'JACCARD: missing bench.ruchy in %s\n' "${dir}" >&2
            return 1
        fi
        if [ ! -s "${dir}/bench.ruchy" ]; then
            printf 'JACCARD: empty 0-byte file %s/bench.ruchy\n' "${dir}" >&2
            return 1
        fi
        files+=("${dir}/bench.ruchy")
    done
    if [ "${#files[@]}" -lt 2 ]; then
        printf 'JACCARD: need at least 2 bench.ruchy files (found %d)\n' "${#files[@]}" >&2
        return 1
    fi

    awk -v thresh="${threshold}" '
    function tokenize(line, fidx,    n, i, tok) {
        sub(/--.*/, "", line)
        sub(/\/\/.*/, "", line)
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
            if (tok_count[i] == 0) {
                printf("CLONE: file %s has zero non-comment tokens\n", fname[i]) > "/dev/stderr"
                failed = 1
            }
        }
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

    local ruchy_exe="${tmp_dir}/${name}_ruchy"
    local rs_exe="${tmp_dir}/${name}_rs"
    local c_exe="${tmp_dir}/${name}_c"
    local out_run="${tmp_dir}/${name}.run.out"
    local out_build="${tmp_dir}/${name}.build.out"
    local out_rs="${tmp_dir}/${name}.rs.out"
    local out_c="${tmp_dir}/${name}.c.out"
    local work_file="${tmp_dir}/${name}.work"

    if [ -n "${ruchy_bin}" ]; then
        RUCHY_VRC_WORKFILE="${work_file}.run" "${ruchy_bin}" run "${ruchy_src}" >"${out_run}" || {
            printf 'RUN FAIL [%s]: ruchy run failed\n' "${name}" >&2
            return 1
        }
        if [ "${RUCHY_BUILD_PROVE}" = "1" ]; then
            "${ruchy_bin}" build --prove "${ruchy_src}" -o "${ruchy_exe}" >/dev/null || {
                printf 'BUILD FAIL [%s]: ruchy build --prove failed\n' "${name}" >&2
                return 1
            }
        else
            "${ruchy_bin}" build "${ruchy_src}" -o "${ruchy_exe}" >/dev/null || {
                printf 'BUILD FAIL [%s]: ruchy build failed\n' "${name}" >&2
                return 1
            }
        fi
        RUCHY_VRC_WORKFILE="${work_file}.build" "${ruchy_exe}" >"${out_build}" || {
            printf 'RUN FAIL [%s]: ruchy built binary failed\n' "${name}" >&2
            return 1
        }
        if [ ! -s "${out_run}" ] || [ ! -s "${out_build}" ]; then
            printf 'EMPTY OUTPUT [%s]: ruchy produced empty stdout\n' "${name}" >&2
            return 1
        fi
    fi

    rustc -C opt-level=3 "${rs_src}" -o "${rs_exe}" || {
        printf 'BUILD FAIL [%s]: rustc failed\n' "${name}" >&2
        return 1
    }
    RUCHY_VRC_WORKFILE="${work_file}.rs" "${rs_exe}" >"${out_rs}" || {
        printf 'RUN FAIL [%s]: rust binary failed\n' "${name}" >&2
        return 1
    }

    cc -O3 -std=c11 -ffp-contract=off -Wall -Wextra -Werror "${c_src}" -lm -o "${c_exe}" || {
        printf 'BUILD FAIL [%s]: cc failed\n' "${name}" >&2
        return 1
    }
    RUCHY_VRC_WORKFILE="${work_file}.c" "${c_exe}" >"${out_c}" || {
        printf 'RUN FAIL [%s]: c binary failed\n' "${name}" >&2
        return 1
    }

    if [ ! -s "${out_rs}" ] || [ ! -s "${out_c}" ]; then
        printf 'EMPTY OUTPUT [%s]: rustc or cc produced empty stdout\n' "${name}" >&2
        return 1
    fi

    if ! cmp -s "${out_rs}" "${out_c}"; then
        printf 'PARITY FAIL [%s]: rustc stdout != cc stdout\n' "${name}" >&2
        return 1
    fi
    if [ -n "${ruchy_bin}" ]; then
        if ! cmp -s "${out_run}" "${out_build}"; then
            printf 'PARITY FAIL [%s]: ruchy run stdout != ruchy build stdout\n' "${name}" >&2
            return 1
        fi
        if ! cmp -s "${out_run}" "${out_rs}"; then
            printf 'PARITY FAIL [%s]: ruchy stdout != rustc stdout\n' "${name}" >&2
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
    local prefix
    local seen_prefixes=" "

    validate_bounds "${min_count}" "${MAX_JACCARD}" || return 1

    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        prefix="$(basename "${dir}" | cut -d_ -f1)"
        case "${seen_prefixes}" in
            *" ${prefix} "*)
                printf 'DUPLICATE: duplicate triplet prefix %s in %s\n' "${prefix}" "${suite_dir}" >&2
                return 1
                ;;
        esac
        seen_prefixes="${seen_prefixes}${prefix} "
        if [ ! -s "${dir}/bench.ruchy" ] || [ ! -s "${dir}/bench.rs" ] || [ ! -s "${dir}/bench.c" ]; then
            printf 'INCOMPLETE: %s missing or empty bench.{ruchy,rs,c}\n' "${dir}" >&2
            return 1
        fi
        count=$((count + 1))
    done

    if [ "${count}" -lt "${min_count}" ]; then
        printf 'VACUITY: found %d triplets, require >= %d\n' "${count}" "${min_count}" >&2
        return 1
    fi

    check_tampering "${suite_dir}" || return 1
    if [ "${count}" -ge 2 ]; then
        check_jaccard "${suite_dir}" "${MAX_JACCARD}" || return 1
    fi

    local tmp_dir
    make_temp_dir
    tmp_dir="${REPLY}"

    for dir in "${suite_dir}"/[0-9][0-9][0-9]_*; do
        [ -d "${dir}" ] || continue
        check_triplet_parity "${dir}" "${ruchy_bin}" "${tmp_dir}" || return 1
    done

    printf 'PASS: FALSIFY-ZDEP-009 verified %d triplets\n' "${count}"
    return 0
}

expect_fail_with() {
    local tag="$1"
    local label="$2"
    shift 2
    local err_file="$1"
    shift
    if "$@" >/dev/null 2>"${err_file}"; then
        die "self-test (${label}) unexpectedly succeeded"
    fi
    if ! grep -q "${tag}" "${err_file}"; then
        die "self-test (${label}) failed without expected tag '${tag}'"
    fi
}

run_self_test() {
    local st_dir
    make_temp_dir
    st_dir="${REPLY}"
    local err_file="${st_dir}/stderr.log"

    # Build a tiny fake ruchy shim for deterministic positive & negative parity tests
    local shim_ok="${st_dir}/ruchy_ok.sh"
    cat > "${shim_ok}" <<'SHIM'
#!/usr/bin/env bash
set -euo pipefail
cmd="$1"
shift
if [ "${cmd}" = "run" ]; then
    printf '42\n'
elif [ "${cmd}" = "build" ]; then
    out=""
    while [ "$#" -gt 0 ]; do
        if [ "$1" = "-o" ]; then
            out="$2"
            shift 2
        else
            shift
        fi
    done
    printf '#!/usr/bin/env bash\nprintf "42\\n"\n' > "${out}"
    chmod +x "${out}"
fi
SHIM
    chmod +x "${shim_ok}"

    local shim_bad="${st_dir}/ruchy_bad.sh"
    cat > "${shim_bad}" <<'SHIM'
#!/usr/bin/env bash
set -euo pipefail
cmd="$1"
shift
if [ "${cmd}" = "run" ]; then
    printf '42\n'
elif [ "${cmd}" = "build" ]; then
    out=""
    while [ "$#" -gt 0 ]; do
        if [ "$1" = "-o" ]; then
            out="$2"
            shift 2
        else
            shift
        fi
    done
    printf '#!/usr/bin/env bash\nprintf "99\\n"\n' > "${out}"
    chmod +x "${out}"
fi
SHIM
    chmod +x "${shim_bad}"

    # 1. Positive passing triplet (full 4-way parity with fake ruchy shim)
    mkdir -p "${st_dir}/pass/001_ok"
    printf 'def main : Int := 42\n' > "${st_dir}/pass/001_ok/bench.ruchy"
    printf 'fn main() { println!("42"); }\n' > "${st_dir}/pass/001_ok/bench.rs"
    printf '#include <stdio.h>\nint main(void){printf("42\\n");return 0;}\n' > "${st_dir}/pass/001_ok/bench.c"
    verify_suite "${st_dir}/pass" "${shim_ok}" 1 >/dev/null || die "self-test 1 (positive triplet) failed"

    # 2. Anti-vacuity: empty directory must fail
    mkdir -p "${st_dir}/empty"
    expect_fail_with "VACUITY:" "anti-vacuity" "${err_file}" verify_suite "${st_dir}/empty" "" 1

    # 3. Incomplete triplet: missing bench.c must fail
    mkdir -p "${st_dir}/incomplete/001_part"
    printf 'def main : Int := 1\n' > "${st_dir}/incomplete/001_part/bench.ruchy"
    printf 'fn main() { println!("1"); }\n' > "${st_dir}/incomplete/001_part/bench.rs"
    expect_fail_with "INCOMPLETE:" "incomplete triplet" "${err_file}" verify_suite "${st_dir}/incomplete" "" 1

    # 4. Tampering (Rust): unsafe / core::arch / include! in bench.rs must fail
    mkdir -p "${st_dir}/tamper_rs/001_bad"
    printf 'def main : Int := 1\n' > "${st_dir}/tamper_rs/001_bad/bench.ruchy"
    printf 'use core :: arch::x86_64;\nfn main() { println!("1"); }\n' > "${st_dir}/tamper_rs/001_bad/bench.rs"
    printf '#include <stdio.h>\nint main(void){printf("1\\n");return 0;}\n' > "${st_dir}/tamper_rs/001_bad/bench.c"
    expect_fail_with "TAMPER:" "Rust core::arch" "${err_file}" check_tampering "${st_dir}/tamper_rs"

    # 5. Tampering (C): quoted SIMD header / __builtin_ / pragma target must fail
    mkdir -p "${st_dir}/tamper_c/001_bad"
    printf 'def main : Int := 1\n' > "${st_dir}/tamper_c/001_bad/bench.ruchy"
    printf 'fn main() { println!("1"); }\n' > "${st_dir}/tamper_c/001_bad/bench.rs"
    printf '#include "immintrin.h"\nint main(void){return 0;}\n' > "${st_dir}/tamper_c/001_bad/bench.c"
    expect_fail_with "TAMPER:" "C quoted immintrin.h" "${err_file}" check_tampering "${st_dir}/tamper_c"

    # 6. Anti-clone: identical bench.ruchy even with comment stuffing must fail
    mkdir -p "${st_dir}/clone/001_a" "${st_dir}/clone/002_b"
    printf 'def main : Int :=\n  let x := 42\n  x + 1\n' > "${st_dir}/clone/001_a/bench.ruchy"
    printf 'def main : Int :=\n  let x := 42\n  x + 1\n-- unique junk words one two three four five six seven eight nine ten\n' > "${st_dir}/clone/002_b/bench.ruchy"
    expect_fail_with "CLONE:" "comment-stuffed clone" "${err_file}" check_jaccard "${st_dir}/clone" "${MAX_JACCARD}"

    # 7. Output parity mismatch: divergent Rust vs C must fail
    mkdir -p "${st_dir}/mismatch/001_div" "${st_dir}/mismatch/tmp"
    printf 'def main : Int := 1\n' > "${st_dir}/mismatch/001_div/bench.ruchy"
    printf 'fn main() { println!("1"); }\n' > "${st_dir}/mismatch/001_div/bench.rs"
    printf '#include <stdio.h>\nint main(void){printf("2\\n");return 0;}\n' > "${st_dir}/mismatch/001_div/bench.c"
    expect_fail_with "PARITY FAIL" "Rust vs C mismatch" "${err_file}" check_triplet_parity "${st_dir}/mismatch/001_div" "" "${st_dir}/mismatch/tmp"

    # 8. Output parity mismatch: ruchy run vs ruchy build mismatch must fail
    expect_fail_with "PARITY FAIL" "ruchy run vs build mismatch" "${err_file}" check_triplet_parity "${st_dir}/pass/001_ok" "${shim_bad}" "${st_dir}/mismatch/tmp"

    # 9. Empty stdout must fail
    mkdir -p "${st_dir}/empty_out/001_silent" "${st_dir}/empty_out/tmp"
    printf 'def main : Int := 1\n' > "${st_dir}/empty_out/001_silent/bench.ruchy"
    printf 'fn main() {}\n' > "${st_dir}/empty_out/001_silent/bench.rs"
    printf 'int main(void){return 0;}\n' > "${st_dir}/empty_out/001_silent/bench.c"
    expect_fail_with "EMPTY OUTPUT" "empty stdout" "${err_file}" check_triplet_parity "${st_dir}/empty_out/001_silent" "" "${st_dir}/empty_out/tmp"

    printf 'PASS: verify.sh --self-test (9/9 positive & negative gates enforced)\n'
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
