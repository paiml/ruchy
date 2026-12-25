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
    -* | @*) build "$@" ;;
    *.rs)
        [ -z "$src" ] || build "$@"
        src=$arg
        ;;
    incremental=* | *link-arg* | *linker* | *target?cpu=native* | *profile?use*) build "$@" ;;
    *) options+=("$arg") ;;
    esac
done
if [ -z "$out" ] || [ ! -f "$src" ]; then build "$@"; fi
# A device, such as `/dev/null`: as root, putting a file in its place would remove it.
if [ -e "$out" ] && [ ! -f "$out" ]; then build "$@"; fi
# The programs of `ruchy replace` begin with their parts: `#[path = "way0.rs"]` and `mod way0;`, for
# a file beside the text. Those go in too, by name and digest. Only the first lines count: further
# down such a pair can be in a `mod` with a body, and for a file in another folder.
parts=() folder=$(dirname "$src")
while read -r where && read -r what; do
    [[ $where =~ ^'#[path = "'([a-z0-9_]+)'.rs"]'$ ]] || break
    part=$folder/${BASH_REMATCH[1]}.rs
    if [ "$what" != "mod ${BASH_REMATCH[1]};" ] || [ ! -f "$part" ]; then break; fi
    parts+=("$part")
done <"$src"
# The text must be all that goes in: no other file, and nothing of the environment. So each `mod`
# has its text with it or is one of the parts, `env` is only the module of that name, and there is
# no `include`, no `.incbin` and no `file!`. The words count wherever they stand: a text with one of
# them in a comment is built too.
words=$(cat "$src" "${parts[@]}" | tr '\n' ' ')
count() { { grep -oE "$1" <<<"$words" || true; } | wc -l; }
if [ "$(count '\b(include|include_str|include_bytes|incbin|option_env)\b|\bfile *(!|as\b)')" != 0 ] ||
    [ "$(count '\benv\b')" != "$(count '\benv *(::|;)')" ] ||
    [ "$(count '\bmod\b')" != $(($(count '\bmod +[A-Za-z0-9_]+ *\{') + ${#parts[@]})) ]; then
    build "$@"
fi

digests=()
for part in "${parts[@]}"; do digests+=("${part##*/} $(sha256sum <"$part")"); done
key=$({ printf '%s\n' "$version" "${src##*/}" "${options[@]}" "${digests[@]}" && cat "$src"; } | sha256sum)
kept=$cache/${key%% *}
if [ -f "$kept" ]; then
    touch -c "$kept"
    rm -f "$out"
    cp "$kept" "$out"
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
