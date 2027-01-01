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

SELF_TEST_TMP=""

run_self_test() {
    local script_path stub_rustc cache_dir calls_file work_dir rc calls_before calls_after err_val bypass_src
    script_path=$(realpath -- "$0")

    SELF_TEST_TMP=$(mktemp -d)
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    stub_rustc="$SELF_TEST_TMP/real-rustc"
    cache_dir="$SELF_TEST_TMP/cache"
    calls_file="$SELF_TEST_TMP/calls"
    work_dir="$SELF_TEST_TMP/work"
    mkdir -p "$work_dir"

    cat >"$stub_rustc" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"$(dirname "$0")/calls"
out="" src=""
while [ $# -gt 0 ]; do
    case "$1" in
        -o) out="${2:-}"; shift ;;
        *.rs) src="$1" ;;
    esac
    shift
done
[ -n "$src" ] || { echo "rustc 1.0"; exit 0; }
if grep -q "TRIGGER_ERR" "$src"; then
    echo "error: synthetic compile error" >&2
    exit 1
fi
if grep -q "TRIGGER_WARN" "$src"; then
    echo "warning: synthetic warning" >&2
fi
cp "$src" "$out"
if [ -f "$out" ]; then
    chmod 755 "$out"
fi
STUB
    chmod +x "$stub_rustc"

    count_calls() {
        if [ -f "$calls_file" ]; then
            wc -l <"$calls_file" | tr -d ' '
        else
            echo 0
        fi
    }

    # 1. Cache miss -> builds -> cache hit (stub called once)
    printf '%s\n' 'fn main() {}' >"$work_dir/a.rs"
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" --edition 2021 -O -o "$work_dir/a" "$work_dir/a.rs"
    if [ "$(count_calls)" -ne 1 ] || [ ! -x "$work_dir/a" ]; then
        echo "FAIL: cache miss did not build once" >&2
        exit 1
    fi
    rm -f "$work_dir/a"
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" --edition 2021 -O -o "$work_dir/a" "$work_dir/a.rs"
    if [ "$(count_calls)" -ne 1 ] || [ ! -x "$work_dir/a" ] || ! cmp -s "$work_dir/a" "$work_dir/a.rs"; then
        echo "FAIL: cache hit did not reuse cached binary" >&2
        exit 1
    fi

    # 2. RUSTC_VERSION change -> rebuilds
    calls_before=$(count_calls)
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v2" \
        bash "$script_path" --edition 2021 -O -o "$work_dir/a" "$work_dir/a.rs"
    calls_after=$(count_calls)
    if [ "$calls_after" -ne $((calls_before + 1)) ]; then
        echo "FAIL: RUSTC_VERSION change did not rebuild" >&2
        exit 1
    fi

    # 3. Option change -> rebuilds
    calls_before=$(count_calls)
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" --edition 2021 -O -C debuginfo=0 -o "$work_dir/a" "$work_dir/a.rs"
    calls_after=$(count_calls)
    if [ "$calls_after" -ne $((calls_before + 1)) ]; then
        echo "FAIL: option change did not rebuild" >&2
        exit 1
    fi

    # 4. Stderr warning -> not cached
    printf '%s\n' 'fn main() { /* TRIGGER_WARN */ }' >"$work_dir/warn.rs"
    calls_before=$(count_calls)
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" -O -o "$work_dir/warn" "$work_dir/warn.rs" 2>"$SELF_TEST_TMP/warn1.err"
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" -O -o "$work_dir/warn" "$work_dir/warn.rs" 2>"$SELF_TEST_TMP/warn2.err"
    calls_after=$(count_calls)
    err_val=$(cat "$SELF_TEST_TMP/warn2.err")
    if [ "$calls_after" -ne $((calls_before + 2)) ] || [[ "$err_val" != *"warning: synthetic warning"* ]]; then
        echo "FAIL: warning build was cached or dropped stderr: calls=$calls_after err=[$err_val]" >&2
        exit 1
    fi

    # 5. Compile error -> nonzero exit and not cached
    printf '%s\n' 'fn main() { /* TRIGGER_ERR */ }' >"$work_dir/err.rs"
    calls_before=$(count_calls)
    rc=0
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" -O -o "$work_dir/err" "$work_dir/err.rs" 2>"$SELF_TEST_TMP/err1.err" || rc=$?
    if [ "$rc" -eq 0 ]; then
        echo "FAIL: compile error exited 0" >&2
        exit 1
    fi
    rc=0
    RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
        bash "$script_path" -O -o "$work_dir/err" "$work_dir/err.rs" 2>"$SELF_TEST_TMP/err2.err" || rc=$?
    calls_after=$(count_calls)
    err_val=$(cat "$SELF_TEST_TMP/err2.err")
    if [ "$rc" -eq 0 ] || [ "$calls_after" -ne $((calls_before + 2)) ] || [[ "$err_val" != *"error: synthetic compile error"* ]]; then
        echo "FAIL: compile error control failed: rc=$rc calls=$calls_after err=[$err_val]" >&2
        exit 1
    fi

    # 6. include_str! / env! / unexpanded mod foo; -> bypasses cache
    for bypass_src in \
        'const S: &str = include_str!("x"); fn main() {}' \
        'const E: &str = env!("HOME"); fn main() {}' \
        'mod foo; fn main() {}'; do
        printf '%s\n' "$bypass_src" >"$work_dir/bypass.rs"
        calls_before=$(count_calls)
        RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
            bash "$script_path" -O -o "$work_dir/bypass" "$work_dir/bypass.rs"
        RUSTC_REAL="$stub_rustc" RUSTC_CACHE="$cache_dir" RUSTC_VERSION="v1" \
            bash "$script_path" -O -o "$work_dir/bypass" "$work_dir/bypass.rs"
        calls_after=$(count_calls)
        if [ "$calls_after" -ne $((calls_before + 2)) ]; then
            echo "FAIL: cache bypass failed for [$bypass_src]" >&2
            exit 1
        fi
    done

    echo "SELF-TEST OK: rustc-cache.sh self-test passed"
    exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
    run_self_test
fi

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
