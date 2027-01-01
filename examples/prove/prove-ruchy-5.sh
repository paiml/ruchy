#!/usr/bin/env bash
# prove-ruchy-5.sh — fully bootstrapped proof that every Ruchy 5.0 claim in the
# Pragmatic AI Labs campaign holds, from a bare machine to each example.
#
# Bootstraps itself: if no Rust >= 1.91 is on PATH it installs a PRIVATE
# rustup toolchain inside a temp dir (your ~/.cargo and ~/.rustup are not
# touched) and deletes it afterwards.
#
# Needs only: bash, curl, tar, a C linker (cc), network to crates.io and
# static.rust-lang.org. Linux or macOS.
#
# Usage:  bash prove-ruchy-5.sh            # run, clean up after
#         bash prove-ruchy-5.sh --self-test # offline self-test (no network, no rustup)
#         KEEP=1 bash prove-ruchy-5.sh     # keep the work dir for inspection
#         FRESH=1 bash prove-ruchy-5.sh    # ignore any installed Rust; bootstrap a private one
#         WORK_BASE=/big/disk bash prove-ruchy-5.sh  # put the work dir (and cargo's
#                                          # TMPDIR) on another disk; default ${TMPDIR:-/tmp}
#         QUIET=1 bash prove-ruchy-5.sh    # PASS/FAIL lines only, no example listings
#         RUST_TOOLCHAIN=1.100.1 FRESH=1 bash prove-ruchy-5.sh  # pin the private toolchain
# Exit:   0 all checks pass, 1 a check failed, 2 a prerequisite is missing.
set -euo pipefail

VERSION="${RUCHY_VERSION:-5.0.0}"
MSRV_MINOR=91
KEEP="${KEEP:-0}"
FRESH="${FRESH:-0}"
QUIET="${QUIET:-0}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Colour only on a terminal, and never when NO_COLOR is set (no-color.org).
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_OK=$'\033[1;32m'
    C_BAD=$'\033[1;31m'
    C_HEAD=$'\033[1;38;5;208m'
    C_CMD=$'\033[1;36m'
    C_DIM=$'\033[2m'
    C_OFF=$'\033[0m'
else
    C_OK=""
    C_BAD=""
    C_HEAD=""
    C_CMD=""
    C_DIM=""
    C_OFF=""
fi
PASS=0
FAIL=0

ok() {
    PASS=$((PASS + 1))
    printf '%sPASS%s  %s\n' "${C_OK}" "${C_OFF}" "$1"
}

bad() {
    FAIL=$((FAIL + 1))
    printf '%sFAIL%s  %s\n' "${C_BAD}" "${C_OFF}" "$1"
}

section() {
    printf '\n%s== %s%s\n' "${C_HEAD}" "$1" "${C_OFF}"
}

# check_eq NAME EXPECTED ACTUAL
check_eq() {
    if [ "$2" = "$3" ]; then
        ok "$1"
    else
        bad "$1 (expected '$2', got '$3')"
    fi
}

# check_has NAME NEEDLE HAYSTACK
check_has() {
    case "$3" in
        *"$2"*) ok "$1" ;;
        *) bad "$1 (missing '$2' in: $3)" ;;
    esac
}

need() {
    if ! command -v "$1" >/dev/null 2>&1; then
        printf 'PREREQ  missing required tool: %s\n' "$1" >&2
        exit 2
    fi
}

# show_file LABEL FILE -> print a file, indented, under a "$ cat" header
show_file() {
    [ "${QUIET}" = "1" ] && return 0
    printf '\n  %s$ cat %s%s\n' "${C_CMD}" "$1" "${C_OFF}"
    sed "s/^/  ${C_DIM}|${C_OFF} /" "$2"
}

# show_out CMDLINE FILE -> print a command line and its captured output
show_out() {
    [ "${QUIET}" = "1" ] && return 0
    printf '\n  %s$ %s%s\n' "${C_CMD}" "$1" "${C_OFF}"
    sed -e "s|${WORK}/ruchy-${VERSION}/||g" -e "s|${WORK}/adv/||g" -e "s/^/  ${C_DIM}|${C_OFF} /" "$2"
}

# run_rc OUTFILE CMD...  -> runs CMD, stdout+stderr to OUTFILE, prints exit code
run_rc() {
    local out="$1"
    shift
    local rc=0
    "$@" >"${out}" 2>&1 || rc=$?
    printf '%s' "${rc}"
}
die() {
    printf 'PREREQ  %s\n' "$1" >&2
    exit 2
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

sha256_stdin() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum | cut -d' ' -f1
    else
        shasum -a 256 | cut -d' ' -f1
    fi
}

rust_ok() {
    command -v cargo >/dev/null 2>&1 || return 1
    command -v rustc >/dev/null 2>&1 || return 1
    local minor
    minor="$(rustc --version | sed -n 's/^rustc 1\.\([0-9][0-9]*\)\..*/\1/p')"
    [ -n "${minor}" ] && [ "${minor}" -ge "${MSRV_MINOR}" ]
}

SELF_TEST_TMP=""

run_self_test() {
    local script_path bash_bin rc out_val ver t p
    script_path="${HERE}/$(basename "${BASH_SOURCE[0]}")"
    bash_bin="$(command -v bash)"

    SELF_TEST_TMP="$(mktemp -d)"
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    # 1. Positive + negative MSRV version checks via stubbed rustc/cargo
    mkdir -p "$SELF_TEST_TMP/rust-stub"
    cat > "$SELF_TEST_TMP/rust-stub/cargo" <<'STUB'
#!/usr/bin/env bash
printf 'cargo 1.91.0\n'
STUB
    cat > "$SELF_TEST_TMP/rust-stub/rustc" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "${FAKE_RUSTC_VERSION:-}"
STUB
    chmod +x "$SELF_TEST_TMP/rust-stub/cargo" "$SELF_TEST_TMP/rust-stub/rustc"

    for ver in "rustc 1.91.0 (000000000 2025-10-30)" "rustc 1.100.1 (111111111 2026-01-01)"; do
        if ! (PATH="$SELF_TEST_TMP/rust-stub:$PATH" FAKE_RUSTC_VERSION="$ver" rust_ok); then
            printf 'FAIL: MSRV positive control rejected: [%s]\n' "$ver" >&2
            exit 1
        fi
    done

    for ver in "rustc 1.90.9 (000000000 2025-09-01)" "rustc 0.99.0 (000000000 2024-01-01)" "" "malformed-version" "rustc 1..0"; do
        if (PATH="$SELF_TEST_TMP/rust-stub:$PATH" FAKE_RUSTC_VERSION="$ver" rust_ok); then
            printf 'FAIL: MSRV negative control accepted: [%s]\n' "$ver" >&2
            exit 1
        fi
    done

    # 2. Missing prerequisite checks (exit 2, strictly offline)
    mkdir -p "$SELF_TEST_TMP/no-curl" "$SELF_TEST_TMP/no-cc" "$SELF_TEST_TMP/work"
    for t in dirname basename mkdir mktemp rm uname; do
        p="$(command -v "$t")"
        if [ -x "$p" ]; then
            ln -sf "$p" "$SELF_TEST_TMP/no-curl/$t"
            ln -sf "$p" "$SELF_TEST_TMP/no-cc/$t"
        fi
    done
    # no-curl: missing curl -> exit 2
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/no-curl" WORK_BASE="$SELF_TEST_TMP/work" "$bash_bin" "$script_path" 2>&1)" || rc=$?
    if [ "$rc" -ne 2 ] || [[ "$out_val" != *"missing required tool: curl"* ]]; then
        printf 'FAIL: missing curl control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi
    # no-cc: curl, tar, sha256sum present as stubs, cc absent -> exit 2
    for t in curl tar sha256sum; do
        printf '#!/usr/bin/env bash\nexit 99\n' > "$SELF_TEST_TMP/no-cc/$t"
        chmod +x "$SELF_TEST_TMP/no-cc/$t"
    done
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/no-cc" WORK_BASE="$SELF_TEST_TMP/work" "$bash_bin" "$script_path" 2>&1)" || rc=$?
    if [ "$rc" -ne 2 ] || [[ "$out_val" != *"no C linker"* ]]; then
        printf 'FAIL: missing cc control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 3. Unknown CLI argument rejection (exit 2)
    rc=0
    out_val="$("$bash_bin" "$script_path" --unknown-flag 2>&1)" || rc=$?
    if [ "$rc" -ne 2 ] || [[ "$out_val" != *"usage:"* ]]; then
        printf 'FAIL: unknown flag control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi
    rc=0
    out_val="$("$bash_bin" "$script_path" extra1 extra2 2>&1)" || rc=$?
    if [ "$rc" -ne 2 ] || [[ "$out_val" != *"usage:"* ]]; then
        printf 'FAIL: extra args control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 4. Anti-vacuity & check-failure negative control: failing check turns verdict non-zero
    rc=0
    out_val="$(
        C_OK=""
        C_BAD=""
        C_OFF=""
        PASS=0
        FAIL=0
        check_eq "positive-eq" "ok" "ok"
        check_has "positive-has" "sub" "prefix-sub-suffix"
        [ "$PASS" -eq 2 ] && [ "$FAIL" -eq 0 ] || exit 91
        check_eq "negative-eq" "expected" "actual"
        check_has "negative-has" "needle" "haystack"
        [ "$FAIL" -eq 2 ] || exit 92
        if [ "$FAIL" -ne 0 ]; then
            exit 1
        fi
    )" || rc=$?
    if [ "$rc" -ne 1 ] || [[ "$out_val" != *"PASS  positive-eq"* ]] || [[ "$out_val" != *"FAIL  negative-eq"* ]]; then
        printf 'FAIL: check-failure verdict control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    printf 'SELF-TEST OK: prove-ruchy-5.sh self-test passed\n'
    exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
    run_self_test
elif [ "$#" -ne 0 ]; then
    printf 'usage: prove-ruchy-5.sh [--self-test]\n' >&2
    exit 2
fi

WORK_BASE="${WORK_BASE:-${TMPDIR:-/tmp}}"
mkdir -p "${WORK_BASE}"
WORK="$(mktemp -d "${WORK_BASE%/}/prove-ruchy.XXXXXX")"
# Every temp file cargo, rustc and rustup make goes inside WORK.
mkdir -p "${WORK}/tmp"
export TMPDIR="${WORK}/tmp"
export CARGO_TARGET_DIR="${WORK}/target"

cleanup() {
    if [ "${KEEP}" = "1" ]; then
        printf 'work dir kept: %s\n' "${WORK}"
    else
        rm -rf "${WORK:?}"
    fi
}
trap cleanup EXIT

section "0. Bootstrap"
printf 'host: %s %s\n' "$(uname -s)" "$(uname -m)"
printf 'work dir: %s\n' "${WORK}"
for tool in curl tar; do
    need "${tool}"
done
if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
    die "need sha256sum or shasum"
fi
if ! command -v cc >/dev/null 2>&1; then
    case "$(uname -s)" in
        Darwin) die "no C linker: run 'xcode-select --install', then re-run" ;;
        *) die "no C linker: install gcc (e.g. 'sudo apt-get install -y build-essential'), then re-run" ;;
    esac
fi
ok "curl, tar, sha256 and cc present"

if [ "${FRESH}" != "1" ] && rust_ok; then
    ok "using installed Rust: $(rustc --version)"
else
    printf 'no Rust >= 1.%s on PATH (or FRESH=1): installing a private toolchain\n' "${MSRV_MINOR}"
    export RUSTUP_HOME="${WORK}/rustup"
    export CARGO_HOME="${WORK}/cargo"
    curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "${WORK}/rustup-init.sh"
    sh "${WORK}/rustup-init.sh" -y --quiet --no-modify-path --profile minimal --default-toolchain "${RUST_TOOLCHAIN:-stable}" >"${WORK}/rustup.log" 2>&1 || {
        tail -20 "${WORK}/rustup.log" >&2
        die "rustup install failed"
    }
    export PATH="${CARGO_HOME}/bin:${PATH}"
    if rust_ok; then
        ok "private Rust installed: $(rustc --version)"
    else
        die "private Rust install did not give rustc >= 1.${MSRV_MINOR}"
    fi
fi
printf '%s\n' "$(cargo --version)"

section "1. Install ruchy ${VERSION} from crates.io"
ROOT="${WORK}/root"
T0="${SECONDS}"
if ! cargo install --locked --root "${ROOT}" ruchy --version "=${VERSION}" >"${WORK}/install.log" 2>&1; then
    tail -15 "${WORK}/install.log" >&2
    die "cargo install failed (log above). If a guard refuses the temp dir, re-run with WORK_BASE=<dir on a data disk>"
fi
RUCHY="${ROOT}/bin/ruchy"
ok "cargo install ruchy =${VERSION} ($((SECONDS - T0)) s, work dir ${WORK})"
check_eq "ruchy --version" "ruchy ${VERSION}" "$("${RUCHY}" --version 2>&1)"

section "2. Zero third-party crates (published lockfile)"
CRATE="${WORK}/ruchy-${VERSION}.crate"
curl -fsSL -o "${CRATE}" "https://static.crates.io/crates/ruchy/ruchy-${VERSION}.crate"
tar -xzf "${CRATE}" -C "${WORK}"
SRC="${WORK}/ruchy-${VERSION}"
printf 'crate sha256: %s\n' "$(sha256 "${CRATE}")"
LOCK="${SRC}/Cargo.lock"
if [ -f "${LOCK}" ]; then
    NAMES="$(sed -n 's/^name = "\(.*\)"$/\1/p' "${LOCK}" | sort)"
    if [ "${QUIET}" != "1" ]; then
        printf '\n  $ grep "^name" Cargo.lock\n'
        printf '%s\n' "${NAMES}" | sed 's/^/  | /'
    fi
    THIRD="$(printf '%s\n' "${NAMES}" | grep -v -e '^ruchy$' -e '^aprender-' || true)"
    check_eq "no third-party crates in Cargo.lock" "" "${THIRD}"
else
    bad "Cargo.lock not shipped in the crate"
fi

section "3. Every corpus program, every syntax (run output == .out)"
CORPUS="${SRC}/corpus"
PROGRAMS=()
for out in "${CORPUS}"/*.out; do
    name="${out##*/}"
    name="${name%.out}"
    case "${name}" in
        *..* | */* | "") printf 'bad program name: %s\n' "${name}" >&2; exit 2 ;;
        *) PROGRAMS+=("${name}") ;;
    esac
done
for p in "${PROGRAMS[@]}"; do
    want="$(cat "${CORPUS}/${p}.out")"
    for skin in ruchy yaml en voice; do
        f="${CORPUS}/${p}.${skin}"
        if [ -f "${f}" ]; then
            got="$("${RUCHY}" run "${f}" 2>&1 || true)"
            check_eq "run ${p}.${skin}" "${want}" "${got}"
        fi
    done
done

show_file "corpus/calls.en" "${CORPUS}/calls.en"
"${RUCHY}" run "${CORPUS}/calls.en" >"${WORK}/calls-en.txt" 2>&1 || true
show_out "ruchy run corpus/calls.en" "${WORK}/calls-en.txt"

section "4. Four syntaxes lower to byte-identical IR"
for p in "${PROGRAMS[@]}"; do
    hashes=""
    for skin in ruchy yaml en voice; do
        f="${CORPUS}/${p}.${skin}"
        if [ -f "${f}" ]; then
            h="$("${RUCHY}" ir "${f}" 2>&1 | sha256_stdin)"
            hashes="${hashes}${h}
"
            if [ "${p}" = "calls" ] && [ "${QUIET}" != "1" ]; then
                printf '  $ ruchy ir corpus/calls.%s | sha256sum\n  | %s\n' "${skin}" "${h}"
            fi
        fi
    done
    uniq_count="$(printf '%s' "${hashes}" | sort -u | grep -c . || true)"
    check_eq "IR identical across syntaxes: ${p}" "1" "${uniq_count}"
done

section "5. README quick start"
check_eq "README: calls.ruchy prints 196418" "196418" "$("${RUCHY}" run "${CORPUS}/calls.ruchy" 2>&1)"
check_eq "README: calls.yaml prints 196418" "196418" "$("${RUCHY}" run "${CORPUS}/calls.yaml" 2>&1)"
check_eq "README: check loop.ruchy exits 0" "0" "$(run_rc "${WORK}/chk.txt" "${RUCHY}" check "${CORPUS}/loop.ruchy")"
check_has "README: prove vector.ruchy lists obligations" "obligations" "$("${RUCHY}" prove "${CORPUS}/vector.ruchy" 2>&1 || true)"
"${RUCHY}" prove "${CORPUS}/calls.ruchy" >"${WORK}/prove.txt" 2>&1 || true
check_has "prove is honest without Lean (calls)" "0 proven" "$(cat "${WORK}/prove.txt")"
show_out "ruchy prove corpus/calls.ruchy" "${WORK}/prove.txt"

section "6. Transpile -> rustc -O -> same output as interpreter (or honest refusal)"
RS="${WORK}/rs"
mkdir -p "${RS}"
MATCHED=0
REFUSED=0
for p in "${PROGRAMS[@]}"; do
    want="$(cat "${CORPUS}/${p}.out")"
    if "${RUCHY}" transpile "${CORPUS}/${p}.ruchy" >"${RS}/${p}.rs" 2>"${RS}/${p}.err"; then
        if rustc -O --edition 2021 "${RS}/${p}.rs" -o "${RS}/${p}" 2>"${RS}/${p}.rustc"; then
            check_eq "transpiled ${p} matches interpreter" "${want}" "$("${RS}/${p}" 2>&1 || true)"
            MATCHED=$((MATCHED + 1))
            check_has "transpiled ${p} forbids unsafe" "#![forbid(unsafe_code)]" "$(head -3 "${RS}/${p}.rs")"
        else
            bad "rustc failed on transpiled ${p}: $(head -3 "${RS}/${p}.rustc")"
        fi
    else
        check_has "transpile ${p} refused honestly" "not yet written as Rust" "$(cat "${RS}/${p}.err")"
        REFUSED=$((REFUSED + 1))
    fi
done
printf 'transpiled and matched: %s, refused: %s\n' "${MATCHED}" "${REFUSED}"
if [ -f "${RS}/calls.rs" ]; then
    head -12 "${RS}/calls.rs" >"${WORK}/calls-rs-head.txt"
    show_out "ruchy transpile corpus/calls.ruchy | head -12" "${WORK}/calls-rs-head.txt"
    "${RS}/calls" >"${WORK}/calls-rs-run.txt" 2>&1 || true
    show_out "rustc -O --edition 2021 calls.rs -o calls && ./calls" "${WORK}/calls-rs-run.txt"
fi
if [ -f "${RS}/cholesky.err" ] && [ -s "${RS}/cholesky.err" ]; then
    show_out "ruchy transpile corpus/cholesky.ruchy" "${RS}/cholesky.err"
fi

section "7. Faults: same fault, exit 3, interpreter and transpiled Rust"
ADV="${WORK}/adv"
mkdir -p "${ADV}"
printf 'def main : Int :=\n  let mut x := 1\n  for i in 0..70 do\n    x := x * 2\n  x\n' >"${ADV}/overflow.ruchy"
printf 'def main : Int := 10 / (3 - 3)\n' >"${ADV}/divzero.ruchy"
printf 'def main : f64 :=\n  let xs := zeros 3\n  xs[5]\n' >"${ADV}/index.ruchy"
printf 'def f (n : Int) : Int := if n == 0 then 0 else 1 + f (n - 1)\ndef main : Int := f 10000000\n' >"${ADV}/deep.ruchy"

check_eq "overflow: exit 3" "3" "$(run_rc "${ADV}/o.txt" "${RUCHY}" run "${ADV}/overflow.ruchy")"
check_has "overflow: message" "the result of integer arithmetic does not fit" "$(cat "${ADV}/o.txt")"
check_eq "divide by zero: exit 3" "3" "$(run_rc "${ADV}/d.txt" "${RUCHY}" run "${ADV}/divzero.ruchy")"
check_has "divide by zero: message" "division by zero" "$(cat "${ADV}/d.txt")"
check_eq "index out of bounds: exit 3" "3" "$(run_rc "${ADV}/i.txt" "${RUCHY}" run "${ADV}/index.ruchy")"
check_has "index out of bounds: message" "index 5 is outside a vector of length 3" "$(cat "${ADV}/i.txt")"
check_eq "runaway recursion: exit 3" "3" "$(run_rc "${ADV}/r.txt" "${RUCHY}" run "${ADV}/deep.ruchy")"
check_has "runaway recursion: message" "calls in progress" "$(cat "${ADV}/r.txt")"
show_file "overflow.ruchy" "${ADV}/overflow.ruchy"
show_out "ruchy run overflow.ruchy   (exit 3)" "${ADV}/o.txt"
show_file "divzero.ruchy" "${ADV}/divzero.ruchy"
show_out "ruchy run divzero.ruchy   (exit 3)" "${ADV}/d.txt"
show_file "index.ruchy" "${ADV}/index.ruchy"
show_out "ruchy run index.ruchy   (exit 3)" "${ADV}/i.txt"
show_out "ruchy run deep.ruchy   (exit 3)" "${ADV}/r.txt"

for p in overflow divzero; do
    "${RUCHY}" transpile "${ADV}/${p}.ruchy" >"${ADV}/${p}.rs"
    rustc -O --edition 2021 "${ADV}/${p}.rs" -o "${ADV}/${p}.bin" 2>/dev/null
    check_eq "transpiled ${p}: exit 3" "3" "$(run_rc "${ADV}/${p}.rust.txt" "${ADV}/${p}.bin")"
done
check_has "transpiled overflow: same message" "the result of integer arithmetic does not fit" "$(cat "${ADV}/overflow.rust.txt")"
check_has "transpiled divide by zero: same message" "division by zero" "$(cat "${ADV}/divzero.rust.txt")"
show_out "./overflow   (transpiled Rust, exit 3)" "${ADV}/overflow.rust.txt"
show_out "./divzero   (transpiled Rust, exit 3)" "${ADV}/divzero.rust.txt"

section "8. YAML with a contract"
cat >"${ADV}/isqrt.yaml" <<'EOF'
def: isqrt
args: {n: Int}
returns: Int
requires: n >= 0
body: |
  let mut r := 0
  while (r + 1) * (r + 1) <= n do
    r := r + 1
  r
---
def: main
returns: Int
body: isqrt 1000000
EOF
# In the demo repo, isqrt.yaml sits beside this script and is the file shown on
# screen. It must equal the built-in copy, so what is shown is what runs.
if [ -f "${HERE}/isqrt.yaml" ]; then
    if cmp -s "${HERE}/isqrt.yaml" "${ADV}/isqrt.yaml"; then
        ok "repo isqrt.yaml is byte-identical to the copy this script runs"
    else
        bad "repo isqrt.yaml differs from the copy this script runs"
    fi
fi
sed 's/isqrt 1000000/isqrt (0 - 5)/' "${ADV}/isqrt.yaml" >"${ADV}/isqrt-bad.yaml"
"${RUCHY}" run "${ADV}/isqrt.yaml" >"${ADV}/good.txt" 2>&1 || true
check_eq "YAML contract holds: isqrt 1000000 = 1000" "1000" "$(cat "${ADV}/good.txt")"
show_file "isqrt.yaml" "${ADV}/isqrt.yaml"
show_out "ruchy run isqrt.yaml" "${ADV}/good.txt"
check_eq "YAML contract broken: exit 3" "3" "$(run_rc "${ADV}/c.txt" "${RUCHY}" run "${ADV}/isqrt-bad.yaml")"
check_has "YAML contract broken: message" "does not hold" "$(cat "${ADV}/c.txt")"
check_has "YAML contract broken: names the requires clause" "requires" "$(cat "${ADV}/c.txt")"
show_out "ruchy run isqrt-bad.yaml   (main calls isqrt (0 - 5); exit 3)" "${ADV}/c.txt"

section "9. Bad input is rejected with a located error (exit 1)"
printf 'def: main\nreturns: Int\nbody: 1 + 2.5\n' >"${ADV}/type.yaml"
printf 'def: main\n  returns: Int\nbody: 42\n' >"${ADV}/indent.yaml"
printf 'def: main\nbody: 42\n' >"${ADV}/noret.yaml"
printf 'def: main\nreturns: Int\nbody: 42\nextra: x\n' >"${ADV}/extra.yaml"
printf 'def main : Int := (1 + \n' >"${ADV}/syntax.ruchy"
printf 'def main : Int := 1 + 2.5\n' >"${ADV}/type.ruchy"
check_eq "YAML type error: exit 1" "1" "$(run_rc "${ADV}/e1.txt" "${RUCHY}" run "${ADV}/type.yaml")"
check_has "YAML type error: message" "needs two operands of one type" "$(cat "${ADV}/e1.txt")"
check_eq "YAML bad indent: exit 1" "1" "$(run_rc "${ADV}/e2.txt" "${RUCHY}" run "${ADV}/indent.yaml")"
check_has "YAML bad indent: message" "indented more than what is above" "$(cat "${ADV}/e2.txt")"
check_eq "YAML missing returns: exit 1" "1" "$(run_rc "${ADV}/e3.txt" "${RUCHY}" run "${ADV}/noret.yaml")"
check_has "YAML missing returns: message" "the declaration has no" "$(cat "${ADV}/e3.txt")"
check_eq "YAML unknown key: exit 1" "1" "$(run_rc "${ADV}/e4.txt" "${RUCHY}" run "${ADV}/extra.yaml")"
check_has "YAML unknown key: message" "is not known here" "$(cat "${ADV}/e4.txt")"
check_eq "syntax error: exit 1" "1" "$(run_rc "${ADV}/e5.txt" "${RUCHY}" run "${ADV}/syntax.ruchy")"
check_has "syntax error: message" "unclosed bracket" "$(cat "${ADV}/e5.txt")"
check_eq "type error (check): exit 1" "1" "$(run_rc "${ADV}/e6.txt" "${RUCHY}" check "${ADV}/type.ruchy")"
show_out "ruchy run type.yaml" "${ADV}/e1.txt"
show_out "ruchy run indent.yaml" "${ADV}/e2.txt"
show_out "ruchy run noret.yaml" "${ADV}/e3.txt"
show_out "ruchy run extra.yaml" "${ADV}/e4.txt"
show_out "ruchy run syntax.ruchy" "${ADV}/e5.txt"
show_out "ruchy check type.ruchy" "${ADV}/e6.txt"

section "10. English syntax is a strict grammar (documented limit)"
printf 'define fib that takes n as Int and gives Int as\n  if n is smaller than 2 then n else (fib of n minus 1) plus (fib of n minus 2)\ndefine main giving Int as fib of 27\n' >"${ADV}/para.en"
check_eq "free-form English paraphrase is rejected: exit 1" "1" "$(run_rc "${ADV}/en.txt" "${RUCHY}" run "${ADV}/para.en")"
check_has "free-form English: message" "cannot be read as the English form" "$(cat "${ADV}/en.txt")"
show_out "ruchy run para.en" "${ADV}/en.txt"

section "Summary"
printf 'ruchy %s: %s passed, %s failed\n' "${VERSION}" "${PASS}" "${FAIL}"
if [ "${FAIL}" -ne 0 ]; then
    exit 1
fi
