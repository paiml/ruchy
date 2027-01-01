#!/usr/bin/env bash
# Check the proofs about count.s and parse_simple.s, starting from nothing but this
# repository.
#
#   check.sh [--conformance N] [WORKDIR]
#   check.sh --self-test
#
# Fetches the x86-64 model Kraken at a fixed commit, adds the instructions in
# kraken.patch, compiles the proofs and the part of the model that they use, and
# prints the axioms that the theorems rest on. Checks also that count.s and
# parse_simple.s assemble to count.bytes and parse_simple.bytes, and that these are
# the bytes of the theorems.
#   --conformance N  also run each instruction of the two N times on this
#                    processor, with random registers and memory, and compare it
#                    with the model. For x86-64 with AVX2, BMI2 and POPCNT only.
#   WORKDIR          work here, keep the files, and use them again next time.
#                    Without it: a temporary directory, removed at the end.
#   RUCHY_LEAN       (environment) the `lean` to use. Without it: the release
#                    that lean/lean.pin names, downloaded and compared with the
#                    SHA-256 there.
#
# Needs git, cmp and od, and 5 GB of disk space, most of it for Lean. To download
# Lean: curl, sha256sum, tar, zstd. For --conformance: gcc.
set -euo pipefail

model_url=https://github.com/AeneasVerif/kraken.git
model_commit=731afe19bf6296926bd1e38f134975c8498fdbfd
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

  # Positive control: required x86_64 artifacts exist and are non-empty
  for artifact in count.s count.bytes parse_simple.s parse_simple.bytes kraken.patch; do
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

  printf 'SELF-TEST OK: lean/asm/x86_64/check.sh self-test passed\n'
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
model=$work/kraken
[ -d "$model/.git" ] || git init -q "$model"
git -C "$model" cat-file -e "$model_commit^{commit}" 2>/dev/null ||
  git -C "$model" fetch -q --depth 1 "$model_url" "$model_commit"
git -C "$model" checkout -q --force "$model_commit"
git -C "$model" clean -fdq
git -C "$model" apply "$here/kraken.patch"
say "Kraken ${model_commit:0:12} with kraken.patch"

# A package with only the libraries that the proofs need
cd "$work"
rm -rf Asm Count Parse Ruchy
cp -R "$here"/{Asm,Count,Parse} "$here"/{Check,SameAsRuchy,Conformance}.lean \
  "$here"/{count,parse_simple}.bytes "$here"/../{RuchyCount,RuchyParse,Digits}.lean .
mkdir Ruchy
cp "$here"/../../Ruchy/{Ir,Rel,Prims}.lean Ruchy
cat > lakefile.toml <<'LAKE'
name = "asm"
defaultTargets = ["Count", "Parse"]

[[lean_lib]]
name = "Kraken"
srcDir = "kraken"
globs = ["Kraken.*"]

# What both proofs need
[[lean_lib]]
name = "Asm"
globs = ["Asm.+"]

[[lean_lib]]
name = "Count"
globs = ["Count.+"]

[[lean_lib]]
name = "Parse"
globs = ["Parse.+"]

# What Ruchy programs mean, and what count.ruchy and parse.ruchy do
[[lean_lib]]
name = "Ruchy"
globs = ["Ruchy.+", "RuchyCount", "RuchyParse", "Digits", "SameAsRuchy"]

[[lean_exe]]
name = "conformance"
root = "Conformance"
LAKE

build() {
  if ! "$bin/lake" build "$@" > build.log 2>&1; then
    grep -A 15 '^error' build.log | head -n 60 >&2
    die "lake build $* failed"
  fi
}
say "compiling the model and the proofs"
build Asm Count Parse Ruchy

# The code, the files with its bytes and the theorems have the same bytes
for name in count parse_simple; do
  "$bin/clang" --target=x86_64-unknown-none-elf -c "$here/$name.s" -o code.o
  "$bin/ld.lld" --image-base=0 -Ttext 0 -e 0 --oformat binary -o code.bin code.o
  od -An -v -tx1 -w16 code.bin | sed 's/^ //' > assembled.bytes
  cmp assembled.bytes "$name.bytes" || die "$name.s does not assemble to $name.bytes"
  say "$name.s assembles to $name.bytes"
done
"$bin/lake" env "$bin/lean" Check.lean || die "Check.lean failed"

# Once more through the kernel of Lean, from the compiled files. With six threads it
# was no faster than with two and used twice the memory.
if [ -x "$bin/leanchecker" ]; then
  modules=({Asm,Count,Parse,Ruchy}/*.lean {RuchyCount,RuchyParse,Digits,SameAsRuchy}.lean)
  modules=("${modules[@]%.lean}")
  LEAN_NUM_THREADS=2 "$bin/lake" env "$bin/leanchecker" "${modules[@]//\//.}" ||
    die "leanchecker failed (under a limit of the address space, see ulimit -v, set LEAN_STACK_SIZE_KB=65536)"
  say "leanchecker accepts all ${#modules[@]} files of the proofs"
else
  say "this Lean has no leanchecker: the proofs were checked once, when they were compiled"
fi

if [ -n "$tests" ]; then
  [ "$(uname -m)" = x86_64 ] || die "--conformance needs an x86-64 processor"
  need gcc
  build conformance
  gcc -O2 -Wall -o run-conformance "$here/conformance.c"
  say "conformance: $tests tests for each instruction of count.s and parse_simple.s"
  .lake/build/bin/conformance "$tests" | ./run-conformance count.bytes parse_simple.bytes ||
    die "the model and this processor differ"
fi
say "done in $SECONDS s"
