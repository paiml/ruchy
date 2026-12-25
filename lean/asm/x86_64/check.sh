#!/usr/bin/env bash
# Check the proofs about count.s and parse_simple.s, starting from nothing but this
# repository.
#
#   check.sh [--conformance N] [WORKDIR]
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
  trap 'rm -rf "$work"' EXIT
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
