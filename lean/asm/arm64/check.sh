#!/usr/bin/env bash
# Check the proof about count.s, starting from nothing but this repository.
#
#   check.sh [--conformance N] [WORKDIR]
#   check.sh --self-test
#
# Fetches the Arm model LNSym at a fixed commit, adds the instructions in
# lnsym.patch, compiles the proof and the part of the model that it uses, and
# prints the axioms that the theorem rests on. Checks also that count.s
# assembles to count.words, and that these are the words of the theorem.
#
#   --conformance N  also run each instruction of count.s N times on this
#                    processor, with random registers and memory, and compare it
#                    with the model. For 64-bit Arm only.
#   WORKDIR          work here, keep the files, and use them again next time.
#                    Without it: a temporary directory, removed at the end.
#   RUCHY_LEAN       (environment) the `lean` to use. Without it: the release
#                    that lean/lean.pin names, downloaded and compared with the
#                    SHA-256 there.
#
# Needs git, cmp and od, and 5 GB of disk space, most of it for Lean. To download
# Lean: curl, sha256sum, tar, zstd. For --conformance: gcc and objdump.
set -euo pipefail

model_url=https://github.com/leanprover/LNSym.git
model_commit=9dbef107d4ffc5d1e9b0816c5b3f70d97c4de57e
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
pin=$here/../../lean.pin

say() { printf 'check.sh: %s\n' "$*"; }
die() { printf 'check.sh: error: %s\n' "$*" >&2; exit 1; }
need() {
  local c
  for c in "$@"; do command -v "$c" >/dev/null || die "$c is needed but not installed"; done
}

validate_pin_file() {
  local pf="$1" line f1 f2 f3 _ hashes=0
  [ -s "$pf" ] || return 1
  while IFS= read -r line || [ -n "$line" ]; do
    read -r f1 f2 f3 _ <<< "$line"
    case "$f1" in
      "" | \#*) continue ;;
      name | version)
        [ -n "$f2" ] || return 1
        ;;
      *)
        [ -n "$f3" ] || return 1
        [[ "$f2" =~ ^[0-9a-f]{64}$ ]] || return 1
        case "$f3" in */* | *..* | "") return 1 ;; esac
        hashes=$((hashes + 1))
        ;;
    esac
  done < "$pf"
  [ "$hashes" -ge 1 ]
}

SELF_TEST_TMP=""

run_self_test() {
  local script_path bash_bin flag rc out_val err_out artifact missing tdir t req p
  local bad_pin_empty bad_pin_no_hashes bad_pin_short bad_pin_upper
  script_path="${here}/$(basename "${BASH_SOURCE[0]}")"
  bash_bin="$(command -v bash)"

  SELF_TEST_TMP="$(mktemp -d)"
  trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf -- "${SELF_TEST_TMP:?}"; fi' EXIT

  # Positive controls: --help and -h exit 0 and print usage
  for flag in --help -h; do
    rc=0
    out_val="$("$bash_bin" "$script_path" "$flag" 2>&1)" || rc=$?
    if [ "$rc" -ne 0 ] || [[ "$out_val" != *"check.sh"* ]] || [[ "$out_val" != *"WORKDIR"* ]]; then
      printf 'FAIL: %s control failed: rc=%s out=[%s]\n' "$flag" "$rc" "$out_val" >&2
      exit 1
    fi
  done

  # Positive control: model_commit is 40 lowercase hex chars
  if [[ ! "$model_commit" =~ ^[0-9a-f]{40}$ ]]; then
    printf 'FAIL: model_commit is not 40 lowercase hex chars: [%s]\n' "$model_commit" >&2
    exit 1
  fi

  # Positive control: lean/lean.pin exists, non-empty, valid 64-lowercase-hex SHA-256 hashes (>= 1)
  if ! validate_pin_file "$pin"; then
    printf 'FAIL: lean.pin validation failed: %s\n' "$pin" >&2
    exit 1
  fi

  # Positive control: required arm64 artifacts exist and are non-empty
  for artifact in count.s count.words lnsym.patch; do
    if [ ! -s "$here/$artifact" ]; then
      printf 'FAIL: missing or empty artifact: %s\n' "$here/$artifact" >&2
      exit 1
    fi
  done

  # Negative control: --self-test combined with other flags/args fails
  rc=0
  out_val="$("$bash_bin" "$script_path" --self-test --help 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ]; then
    printf 'FAIL: --self-test with extra flag should fail: out=[%s]\n' "$out_val" >&2
    exit 1
  fi

  # Negative control: unknown option exits non-zero with "unknown option"
  rc=0
  out_val="$("$bash_bin" "$script_path" --bogus 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"unknown option"* ]]; then
    printf 'FAIL: unknown option control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
    exit 1
  fi

  # Negative control: more than one WORKDIR exits non-zero with "more than one WORKDIR"
  rc=0
  out_val="$("$bash_bin" "$script_path" "$SELF_TEST_TMP/w1" "$SELF_TEST_TMP/w2" 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"more than one WORKDIR"* ]]; then
    printf 'FAIL: extra WORKDIR control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
    exit 1
  fi

  # Negative controls: missing required tools under restricted PATH
  for missing in git cmp od; do
    tdir="$SELF_TEST_TMP/missing-$missing"
    mkdir -p "$tdir"
    for t in dirname basename mktemp rm sed realpath mkdir grep awk; do
      p="$(command -v "$t" 2>/dev/null || true)"
      if [ -n "$p" ] && [ -x "$p" ]; then
        ln -sf "$p" "$tdir/$t"
      fi
    done
    for req in git cmp od; do
      if [ "$req" != "$missing" ]; then
        p="$(command -v "$req" 2>/dev/null || true)"
        if [ -n "$p" ] && [ -x "$p" ]; then
          ln -sf "$p" "$tdir/$req"
        else
          printf '#!/usr/bin/env bash\nexit 0\n' > "$tdir/$req"
          chmod +x "$tdir/$req"
        fi
      fi
    done
    rc=0
    err_out="$(env PATH="$tdir" "$bash_bin" "$script_path" 2>&1 >/dev/null)" || rc=$?
    if [ "$rc" -ne 1 ] || [[ "$err_out" != *"$missing is needed but not installed"* ]] || [[ "$err_out" == *"command not found"* ]]; then
      printf 'FAIL: missing tool (%s) control failed: rc=%s err=[%s]\n' "$missing" "$rc" "$err_out" >&2
      exit 1
    fi
  done

  # Negative controls: tampered/invalid pin SHA-256 fails pin validation helper
  bad_pin_empty="$SELF_TEST_TMP/empty.pin"
  : > "$bad_pin_empty"
  if validate_pin_file "$bad_pin_empty"; then
    printf 'FAIL: empty pin file was accepted\n' >&2
    exit 1
  fi

  bad_pin_no_hashes="$SELF_TEST_TMP/no-hashes.pin"
  printf 'name lean\nversion 4.37.1\n' > "$bad_pin_no_hashes"
  if validate_pin_file "$bad_pin_no_hashes"; then
    printf 'FAIL: pin file without hashes was accepted\n' >&2
    exit 1
  fi

  bad_pin_short="$SELF_TEST_TMP/short-sha.pin"
  printf 'name lean\nversion 4.37.1\nx86_64-linux deadbeef lean-4.37.1-linux.tar.zst\n' > "$bad_pin_short"
  if validate_pin_file "$bad_pin_short"; then
    printf 'FAIL: pin file with invalid sha256 was accepted\n' >&2
    exit 1
  fi

  bad_pin_upper="$SELF_TEST_TMP/upper-sha.pin"
  printf 'name lean\nversion 4.37.1\nx86_64-linux %s lean-4.37.1-linux.tar.zst\n' \
    "DD354D8F12414DE3CA9C53290C70C38F4272BD6D6C9B659DA24FD3438873BEA1" > "$bad_pin_upper"
  if validate_pin_file "$bad_pin_upper"; then
    printf 'FAIL: pin file with uppercase sha256 was accepted\n' >&2
    exit 1
  fi

  printf 'SELF-TEST OK: lean/asm/arm64/check.sh self-test passed\n'
  exit 0
}

for arg in "$@"; do
  if [ "$arg" = "--self-test" ]; then
    if [ "$#" -ne 1 ]; then
      die "--self-test cannot be combined with other options or arguments"
    fi
    run_self_test
  fi
done

tests='' work=''
while [ $# -gt 0 ]; do
  case $1 in
    --conformance) tests=${2:?--conformance needs a number}; shift 2 ;;
    -h | --help) sed -n '2,/^set -/{/^set -/d;s/^# \{0,1\}//;p;}' "${BASH_SOURCE[0]}"; exit 0 ;;
    -*) die "unknown option $1" ;;
    *) [ -z "$work" ] || die "more than one WORKDIR"; work=$1; shift ;;
  esac
done
if [ -n "$work" ]; then
  work=$(realpath -m -- "$work")
  mkdir -p "$work"
else
  work=$(mktemp -d)
  trap 'if [ -n "${work:-}" ] && [ "$work" != "/" ]; then rm -rf -- "${work:?}"; fi' EXIT
fi
need git cmp od

# Lean
if [ -n "${RUCHY_LEAN:-}" ]; then
  lean=$RUCHY_LEAN
else
  case $(uname -s)-$(uname -m) in
    Linux-x86_64) target=x86_64-linux ;;
    Linux-aarch64) target=aarch64-linux ;;
    *) die "lean.pin has no Lean for $(uname -s) $(uname -m); set RUCHY_LEAN" ;;
  esac
  version=$(awk '$1 == "version" { print $2 }' "$pin")
  sum=$(awk -v t="$target" '$1 == t { print $2 }' "$pin")
  archive=$(awk -v t="$target" '$1 == t { print $3 }' "$pin")
  case $archive in */* | *..* | "") die "lean.pin names no archive: $target" ;; esac
  lean=$work/${archive%.tar.zst}/bin/lean
  if [ ! -x "$lean" ]; then
    need curl sha256sum tar zstd
    say "downloading Lean $version"
    curl -fsSL -o "$work/$archive" \
      "https://github.com/leanprover/lean4/releases/download/v$version/$archive"
    printf '%s  %s\n' "$sum" "$work/$archive" | sha256sum -c --quiet - ||
      die "$archive does not have the SHA-256 of lean.pin"
    tar --zstd -xf "$work/$archive" -C "$work"
    rm "$work/$archive"
  fi
fi
bin=$("$lean" --print-prefix)/bin
export PATH="$bin:$PATH"
say "Lean $("$bin/lean" --version | sed "s/.*version \([^,]*\),.*/\1/")"

# The model, exactly as at the commit, and then the patch
model=$work/LNSym
[ -d "$model/.git" ] || git init -q "$model"
git -C "$model" cat-file -e "$model_commit^{commit}" 2>/dev/null ||
  git -C "$model" fetch -q --depth 1 "$model_url" "$model_commit"
git -C "$model" checkout -q --force "$model_commit"
git -C "$model" clean -fdq
git -C "$model" apply "$here/lnsym.patch"
say "LNSym ${model_commit:0:12} with lnsym.patch"

# A package with only the libraries that the proof needs. The lakefile of LNSym
# would fetch two more repositories, for parts that are not used here.
cd "$work"
rm -rf Count Ruchy
cp -R "$here/Count" "$here/Check.lean" "$here/SameAsRuchy.lean" "$here/count.words" \
  "$here/../RuchyCount.lean" .
mkdir Ruchy
cp "$here"/../../Ruchy/{Ir,Rel}.lean Ruchy
cat > lakefile.toml <<'LAKE'
name = "count"
defaultTargets = ["Count"]

[[lean_lib]]
name = "Arm"
srcDir = "LNSym"

[[lean_lib]]
name = "Tactics"
srcDir = "LNSym"

[[lean_lib]]
name = "Specs"
srcDir = "LNSym"

[[lean_lib]]
name = "Count"
globs = ["Count.+"]

# What Ruchy programs mean, and what count.ruchy does
[[lean_lib]]
name = "Ruchy"
globs = ["Ruchy.+", "RuchyCount", "SameAsRuchy"]

[[lean_exe]]
name = "lnsym"
root = "Main"
srcDir = "LNSym"
LAKE

build() {
  if ! "$bin/lake" build "$@" > build.log 2>&1; then
    grep -A 15 '^error' build.log | head -n 60 >&2
    die "lake build $* failed"
  fi
}
say "compiling the model and the proof"
build Count Ruchy

# count.s, count.words and the theorem have the same words
"$bin/clang" --target=aarch64-linux-gnu -c "$here/count.s" -o count.o
"$bin/ld.lld" --image-base=0 -Ttext 0 -e count --oformat binary -o count.bin count.o
od -An -v -tx4 -w4 --endian=little count.bin | tr -d ' ' > assembled.words
cmp assembled.words count.words || die "count.s does not assemble to count.words"
say "count.s assembles to count.words"
"$bin/lake" env "$bin/lean" Check.lean || die "Check.lean failed"

# Once more through the kernel of Lean, from the compiled files
if [ -x "$bin/leanchecker" ]; then
  modules=(Count/*.lean Ruchy/*.lean RuchyCount.lean SameAsRuchy.lean)
  modules=("${modules[@]%.lean}")
  "$bin/lake" env "$bin/leanchecker" "${modules[@]//\//.}" || die "leanchecker failed (it needs more than 64 GB of address space: see ulimit -v)"
  say "leanchecker accepts all ${#modules[@]} files of the proof"
else
  say "this Lean has no leanchecker: the proof was checked once, when it was compiled"
fi

if [ -n "$tests" ]; then
  [ "$(uname -m)" = aarch64 ] || die "--conformance needs a 64-bit Arm processor"
  need gcc objdump
  build lnsym
  say "conformance: $tests tests for each word of count.words"
  (
    cd "$model" || exit 1
    ../.lake/build/bin/lnsym --num-tests "$tests" --words ../count.words
  ) |
    tail -n 12 || die "the model and this processor differ"
fi
say "done in $SECONDS s"
