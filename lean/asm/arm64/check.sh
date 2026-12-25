#!/usr/bin/env bash
# Check the proof about count.s, starting from nothing but this repository.
#
#   check.sh [--conformance N] [WORKDIR]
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
