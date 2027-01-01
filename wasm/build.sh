#!/bin/sh
# Builds the runtime that `ruchy wasm` packs a program into:
# target/wasm32-wasip1/release/ruchy.wasm, with the address of the block
# for the program exported.
#
# Usage:
#   sh wasm/build.sh             # build wasm32-wasip1 runtime
#   sh wasm/build.sh --self-test # offline self-test with stubbed cargo
set -eu

SELF_TEST_TMP=""

run_self_test() {
    st_dir="$(cd "$(dirname "$0")" && pwd -P)"
    st_script="${st_dir}/$(basename "$0")"
    st_sh="$(command -v sh)"
    st_dirname="$(command -v dirname)"

    SELF_TEST_TMP="$(mktemp -d)"
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    st_repo="${SELF_TEST_TMP}/repo"
    mkdir -p "${st_repo}/wasm" "${SELF_TEST_TMP}/stub" "${SELF_TEST_TMP}/nocargo"
    cp "${st_script}" "${st_repo}/wasm/build.sh"

    cat > "${SELF_TEST_TMP}/stub/cargo" <<'STUB'
#!/bin/sh
set -eu
pwd -P > "${WASM_STUB_LOG}.cwd"
printf '%s\n' "$*" > "${WASM_STUB_LOG}.args"
exit "${WASM_STUB_RC:-0}"
STUB
    chmod +x "${SELF_TEST_TMP}/stub/cargo"

    st_want_cwd="$(cd "${st_repo}" && pwd -P)"
    st_want_args="rustc --release --bin ruchy --target wasm32-wasip1 -- -C link-arg=--export=ruchy_program -C link-arg=-zstack-size=67108864"

    # 1. Positive control: invokes cargo from repo root with exact arguments
    st_rc=0
    st_out="$(env PATH="${SELF_TEST_TMP}/stub:${PATH}" WASM_STUB_LOG="${SELF_TEST_TMP}/ok" "${st_sh}" "${st_repo}/wasm/build.sh" 2>&1)" || st_rc=$?
    if [ "${st_rc}" -ne 0 ]; then
        printf 'FAIL: positive control failed: rc=%s out=[%s]\n' "${st_rc}" "${st_out}" >&2
        exit 1
    fi
    if [ ! -s "${SELF_TEST_TMP}/ok.cwd" ] || [ ! -s "${SELF_TEST_TMP}/ok.args" ]; then
        printf 'FAIL: anti-vacuity: stub cargo was not invoked\n' >&2
        exit 1
    fi
    st_got_cwd="$(cat "${SELF_TEST_TMP}/ok.cwd")"
    st_got_args="$(cat "${SELF_TEST_TMP}/ok.args")"
    if [ "${st_got_cwd}" != "${st_want_cwd}" ]; then
        printf 'FAIL: wrong cwd: want=[%s] got=[%s]\n' "${st_want_cwd}" "${st_got_cwd}" >&2
        exit 1
    fi
    if [ "${st_got_args}" != "${st_want_args}" ]; then
        printf 'FAIL: wrong cargo args: want=[%s] got=[%s]\n' "${st_want_args}" "${st_got_args}" >&2
        exit 1
    fi

    # 2. Negative control: stubbed cargo exiting non-zero -> script fails non-zero
    st_rc=0
    st_out="$(env PATH="${SELF_TEST_TMP}/stub:${PATH}" WASM_STUB_LOG="${SELF_TEST_TMP}/fail" WASM_STUB_RC=17 "${st_sh}" "${st_repo}/wasm/build.sh" 2>&1)" || st_rc=$?
    if [ "${st_rc}" -eq 0 ]; then
        printf 'FAIL: non-zero cargo exit was not propagated: out=[%s]\n' "${st_out}" >&2
        exit 1
    fi

    # 3. Negative control: missing cargo -> script fails non-zero
    ln -sf "${st_dirname}" "${SELF_TEST_TMP}/nocargo/dirname"
    st_rc=0
    st_out="$(env PATH="${SELF_TEST_TMP}/nocargo" "${st_sh}" "${st_repo}/wasm/build.sh" 2>&1)" || st_rc=$?
    if [ "${st_rc}" -eq 0 ]; then
        printf 'FAIL: missing cargo was not refused: out=[%s]\n' "${st_out}" >&2
        exit 1
    fi

    # 4. Negative control: unknown flag -> usage error exit 2
    st_rc=0
    st_out="$("${st_sh}" "${st_repo}/wasm/build.sh" --unknown-flag 2>&1)" || st_rc=$?
    if [ "${st_rc}" -ne 2 ]; then
        printf 'FAIL: unknown flag did not exit 2: rc=%s out=[%s]\n' "${st_rc}" "${st_out}" >&2
        exit 1
    fi
    case "${st_out}" in
        *usage:*) ;;
        *)
            printf 'FAIL: unknown flag missing usage message: out=[%s]\n' "${st_out}" >&2
            exit 1
            ;;
    esac

    printf 'SELF-TEST OK: wasm/build.sh self-test passed\n'
    exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
    run_self_test
elif [ "$#" -ne 0 ]; then
    printf 'usage: build.sh [--self-test]\n' >&2
    exit 2
fi

cd "$(dirname "$0")/.." || exit 1
command -v cargo >/dev/null 2>&1 || { printf 'FAIL: cargo missing\n' >&2; exit 1; }
cargo rustc --release --bin ruchy --target wasm32-wasip1 -- \
    -C link-arg=--export=ruchy_program -C link-arg=-zstack-size=67108864
