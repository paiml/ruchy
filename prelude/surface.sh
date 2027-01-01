#!/usr/bin/env bash
# Lists the public functions of the five dependency-free aprender crates,
# one per line, as `crate::file::[Type::]name`. A function of a public
# trait is listed under the trait. Test modules are left out.
#
# usage: surface.sh <aprender checkout> > surface.txt
set -euo pipefail

SELF_TEST_TMP=""

run_self_test() {
    local script_path repo non_git partial sha out_val err_val rc expected
    script_path="$(realpath -- "$0")"

    SELF_TEST_TMP="$(mktemp -d)"
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    # 1. Positive control: full 5-crate git fixture covering pub fn, impl Type,
    #    impl<T: Clone> Type<T>, pub trait, skipping impl Trait for Type and #[cfg(test)].
    repo="${SELF_TEST_TMP}/aprender"
    for crate in tensor rand solve sparse fft; do
        mkdir -p "${repo}/crates/aprender-${crate}/src"
    done

    cat >"${repo}/crates/aprender-tensor/src/z_last.rs" <<'RS'
pub fn z_top() {}
RS

    cat >"${repo}/crates/aprender-tensor/src/a_first.rs" <<'RS'
pub fn alpha() {}

impl Matrix {
    pub fn rows(&self) -> usize { 0 }
    fn private_helper(&self) {}
}

impl Display for Matrix {
    pub fn fmt_trait_skip(&self) {}
}

#[cfg(test)]
mod tests {
    pub fn hidden() {}
}
RS

    cat >"${repo}/crates/aprender-rand/src/rng.rs" <<'RS'
impl<T: Clone> Sampler<T> {
    pub fn draw(&self) {}
}
RS

    cat >"${repo}/crates/aprender-solve/src/lin.rs" <<'RS'
pub trait Solver {
    fn solve(&self);
}
RS

    cat >"${repo}/crates/aprender-sparse/src/csr.rs" <<'RS'
pub const fn nnz() -> usize { 0 }
RS

    cat >"${repo}/crates/aprender-fft/src/plan.rs" <<'RS'
pub fn transform() {}
RS

    git -C "${repo}" init -q
    git -C "${repo}" config user.name "Surface Test"
    git -C "${repo}" config user.email "surface-test@example.invalid"
    git -C "${repo}" config core.hooksPath /dev/null
    git -C "${repo}" config commit.gpgsign false
    git -C "${repo}" add -A
    git -C "${repo}" commit -qm "fixture"
    sha="$(git -C "${repo}" rev-parse HEAD)"

    rc=0
    bash "${script_path}" "${repo}" >"${SELF_TEST_TMP}/pos.out" 2>"${SELF_TEST_TMP}/pos.err" || rc=$?
    out_val="$(cat "${SELF_TEST_TMP}/pos.out")"
    err_val="$(cat "${SELF_TEST_TMP}/pos.err")"
    expected="$(printf '%s\n' \
        "# aprender ${sha}" \
        "tensor::a_first::alpha" \
        "tensor::a_first::Matrix::rows" \
        "tensor::z_last::z_top" \
        "rand::rng::Sampler::draw" \
        "solve::lin::Solver::solve" \
        "sparse::csr::nnz" \
        "fft::plan::transform")"
    if [ "${rc}" -ne 0 ] || [ "${out_val}" != "${expected}" ]; then
        echo "FAIL: positive fixture mismatch: rc=${rc} stderr=[${err_val}] got=[${out_val}] want=[${expected}]" >&2
        exit 1
    fi

    # Anti-vacuity and #[cfg(test)] leak check
    if grep -Fq "hidden" "${SELF_TEST_TMP}/pos.out" || grep -Fq "fmt_trait_skip" "${SELF_TEST_TMP}/pos.out"; then
        echo "FAIL: leaked test or trait-impl symbol in output" >&2
        exit 1
    fi

    # 2. Negative control: missing argument refusal
    rc=0
    bash "${script_path}" >"${SELF_TEST_TMP}/noarg.out" 2>"${SELF_TEST_TMP}/noarg.err" || rc=$?
    err_val="$(cat "${SELF_TEST_TMP}/noarg.err")"
    if [ "${rc}" -eq 0 ] || [[ "${err_val}" != *"usage: surface.sh <aprender checkout>"* ]]; then
        echo "FAIL: missing arg refusal failed: rc=${rc} stderr=[${err_val}]" >&2
        exit 1
    fi

    # 3. Negative control: non-git directory refusal
    non_git="${SELF_TEST_TMP}/not-a-repo"
    mkdir -p "${non_git}"
    rc=0
    bash "${script_path}" "${non_git}" >"${SELF_TEST_TMP}/nongit.out" 2>"${SELF_TEST_TMP}/nongit.err" || rc=$?
    if [ "${rc}" -eq 0 ]; then
        echo "FAIL: non-git dir refusal passed unexpectedly" >&2
        exit 1
    fi

    # 4. Negative control: missing crate directory refusal
    partial="${SELF_TEST_TMP}/partial-repo"
    mkdir -p "${partial}/crates/aprender-tensor/src"
    printf 'pub fn only_one() {}\n' >"${partial}/crates/aprender-tensor/src/lib.rs"
    git -C "${partial}" init -q
    git -C "${partial}" config user.name "Surface Test"
    git -C "${partial}" config user.email "surface-test@example.invalid"
    git -C "${partial}" config core.hooksPath /dev/null
    git -C "${partial}" config commit.gpgsign false
    git -C "${partial}" add -A
    git -C "${partial}" commit -qm "partial"
    rc=0
    bash "${script_path}" "${partial}" >"${SELF_TEST_TMP}/partial.out" 2>"${SELF_TEST_TMP}/partial.err" || rc=$?
    if [ "${rc}" -eq 0 ]; then
        echo "FAIL: missing crate dir refusal passed unexpectedly" >&2
        exit 1
    fi

    echo "SELF-TEST OK: surface.sh self-test passed"
    exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
    run_self_test
fi

src="${1:?usage: surface.sh <aprender checkout>}"
rev="$(git -C "${src}" rev-parse HEAD)"
printf '# aprender %s\n' "${rev}"
for crate in tensor rand solve sparse fft; do
    dir="${src}/crates/aprender-${crate}/src"
    find "${dir}" -name '*.rs' -print | LC_ALL=C sort | while IFS= read -r file; do
        stem="$(basename "${file}" .rs)"
        awk -v prefix="${crate}::${stem}" '
            # What follows the generic parameters of an `impl`; they nest.
            function after_generics(s,   depth, i, c) {
                if (substr(s, 1, 1) != "<") return s
                depth = 0
                for (i = 1; i <= length(s); i++) {
                    c = substr(s, i, 1)
                    if (c == "<") depth++
                    if (c == ">" && --depth == 0) return substr(s, i + 1)
                }
                return ""
            }
            /^#\[cfg\(test\)\]/ { gated = 1; next }
            gated && /^mod [a-z_]+ *\{/ { gated = 0; skipping = 1; next }
            skipping && /^}/ { skipping = 0; next }
            skipping { next }
            gated && (/^ *$/ || /^#\[/) { next }
            { gated = 0 }
            /^impl/ {
                line = $0
                sub(/^impl/, "", line)
                line = after_generics(line)
                sub(/^ */, "", line)
                if (line ~ / for /) { owner = ""; in_block = 1; next }
                sub(/[<{ ].*$/, "", line)
                owner = line; in_block = 1; next
            }
            /^pub trait / {
                line = $0
                sub(/^pub trait */, "", line)
                sub(/[<:{ ].*$/, "", line)
                owner = line; in_block = 2; next
            }
            /^}/ { owner = ""; in_block = 0; next }
            {
                line = $0
                public = (line ~ /^ *pub ((const|async|unsafe|extern "[^"]*") )*fn /)
                in_trait = (in_block == 2 && line ~ /^ *((const|async|unsafe) )*fn /)
                if (!public && !in_trait) next
                sub(/^ *(pub )?((const|async|unsafe|extern "[^"]*") )*fn */, "", line)
                sub(/[<(].*$/, "", line)
                if (in_block && owner == "") next
                if (in_block) print prefix "::" owner "::" line
                else print prefix "::" line
            }
        ' "${file}"
    done
done
