#!/usr/bin/env bash
# Check the proof about count.s, starting from nothing but this repository.
#
#   check.sh [--conformance N] [WORKDIR]
#
# Fetches the x86-64 model Kraken at a fixed commit, adds the instructions in
# kraken.patch, compiles the proof and the part of the model that it uses, and
# prints the axioms that the theorems rest on. Checks also that count.s
# assembles to count.bytes, and that these are the bytes of the theorem.
#   --conformance N  also run each instruction of count.s N times on this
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

tests= work=
while [ $# -gt 0 ]; do
  case $1 in
    --conformance) tests=${2:?--conformance needs a number}; shift 2 ;;
    -h | --help) sed -n '2,/^set -/{/^set -/d;s/^# \{0,1\}//;p;}' "${BASH_SOURCE[0]}"; exit 0 ;;
    -*) die "unknown option $1" ;;
    *) [ -z "$work" ] || die "more than one WORKDIR"; work=$1; shift ;;
  esac
done
if [ -n "$work" ]; then
  mkdir -p "$work"
  work=$(cd "$work" && pwd)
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

# A package with only the libraries that the proof needs
cd "$work"
rm -rf Count Ruchy
cp -R "$here/Count" "$here"/{Check,SameAsRuchy,Conformance}.lean "$here/count.bytes" \
  "$here/../RuchyCount.lean" .
mkdir Ruchy
cp "$here"/../../Ruchy/{Ir,Rel}.lean Ruchy
cat > lakefile.toml <<'LAKE'
name = "count"
defaultTargets = ["Count"]

[[lean_lib]]
name = "Kraken"
srcDir = "kraken"
globs = ["Kraken.*"]

[[lean_lib]]
name = "Count"
globs = ["Count.+"]

# What Ruchy programs mean, and what count.ruchy does
[[lean_lib]]
name = "Ruchy"
globs = ["Ruchy.+", "RuchyCount", "SameAsRuchy"]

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
say "compiling the model and the proof"
build Count Ruchy

# count.s, count.bytes and the theorem have the same bytes
"$bin/clang" --target=x86_64-unknown-none-elf -c "$here/count.s" -o count.o
"$bin/ld.lld" --image-base=0 -Ttext 0 -e count --oformat binary -o count.bin count.o
od -An -v -tx1 -w16 count.bin | sed 's/^ //' > assembled.bytes
cmp assembled.bytes count.bytes || die "count.s does not assemble to count.bytes"
say "count.s assembles to count.bytes"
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
  [ "$(uname -m)" = x86_64 ] || die "--conformance needs an x86-64 processor"
  need gcc
  build conformance
  gcc -O2 -Wall -o run-conformance "$here/conformance.c"
  say "conformance: $tests tests for each instruction of count.s"
  .lake/build/bin/conformance "$tests" | ./run-conformance count.bytes ||
    die "the model and this processor differ"
fi
say "done in $SECONDS s"
