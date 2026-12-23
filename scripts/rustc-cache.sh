#!/usr/bin/env bash
# `rustc` for the tests in CI. A program that this rustc built before from the same text with the
# same options is taken from RUSTC_CACHE and not built again. The tests run it as they always do.
#
# Use: a link to this file with the name `rustc`, first in PATH, and
#   RUSTC_REAL     the rustc to call
#   RUSTC_VERSION  what `rustc -vV` and the linker print of themselves
#   RUSTC_CACHE    a folder
# Whatever this file does not know goes to rustc as it is. What does not build is never kept, and
# neither is a program that came with a warning. A program taken from the folder names, where it
# panics, the folder its text was in when it was built.
set -euo pipefail
real=${RUSTC_REAL:?} cache=${RUSTC_CACHE:?} version=${RUSTC_VERSION:?}

build() { exec "$real" "$@"; }

out='' src='' options=() given=("$@")
for ((i = 0; i < $#; i++)); do
    arg=${given[i]}
    case $arg in
    -o)
        i=$((i + 1))
        out=${given[i]:-}
        ;;
    -O | -A | -C | -D | --edition | --edition=* | --cap-lints | --crate-name | --crate-type | --cfg)
        options+=("$arg")
        ;;
    -*) build "$@" ;;
    *.rs)
        [ -z "$src" ] || build "$@"
        src=$arg
        ;;
    incremental=* | *link-arg* | *linker* | *target-cpu=native*) build "$@" ;;
    *) options+=("$arg") ;;
    esac
done
if [ -z "$out" ] || [ ! -f "$src" ]; then build "$@"; fi
# The text must be all that goes in: no other file, and nothing of the environment.
if grep -qE '\b(include|include_str|include_bytes|env|option_env)!|\bmod +[A-Za-z0-9_]+ *;' "$src"; then
    build "$@"
fi

key=$({ printf '%s\n' "$version" "${src##*/}" "${options[@]}" && cat "$src"; } | sha256sum)
kept=$cache/${key%% *}
if [ -f "$kept" ]; then
    touch -c "$kept"
    cp -f "$kept" "$out"
    exit 0
fi
said=$(mktemp)
trap 'rm -f "$said"' EXIT
"$real" "$@" 2>"$said" || {
    status=$?
    cat "$said" >&2
    exit "$status"
}
cat "$said" >&2
if [ ! -s "$said" ] && [ -x "$out" ]; then
    mkdir -p "$cache"
    new=$(mktemp "$cache/new.XXXXXX")
    cp -p "$out" "$new"
    mv "$new" "$kept"
fi
