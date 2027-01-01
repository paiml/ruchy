#!/usr/bin/env bash
# binary_snapshot.sh — write evidence/binary/snapshot.jsonl, the tracked record
# `pv lint` (extract:binary, schema "binary-snapshot/v1") reads for every cargo
# bin target of this workspace.
#
# WHY THIS EXISTS. At a [workspace] root that declares bin targets, pv's
# extract:binary refuses an absent or empty snapshot (PV-ONT-012: "read zero
# snapshot lines — the extractor measured nothing"), so `pv lint contracts
# --gate shapes` rejects. The gate never runs a binary; this script does, once,
# and the gate's verdict is then a function of the tree.
#
# FORMAT. One JSON line per bin target, LC_ALL=C sorted by package then target,
# no timestamps. Keys, in this order (schema first), as the schema defines them:
#   schema package target name src_path git_sha version version_sha256
#   binary_sha256 help_sha256 help_exit commands options positionals routes tools
# `commands` is every command path under the binary, space-joined, without the
# binary name: each leaf, plus each non-leaf whose Usage shows `[COMMAND]`.
# clap's auto `help` is not a command. An empty surface is [], never omitted.
# Each bin target is built with its own `required-features` (for ruchy: `repl`,
# via `--features repl`) and otherwise the package defaults; no other feature is
# added. `tools` is asked of the binary over stdio (`ruchy mcp`, tools/list);
# without `--features mcp` it answers "MCP support not enabled" and lists none,
# so [] is what that build exposes.
# `routes` is [] and NOT MEASURED: it is declared, never asked of the binary. By
# reading the code `ruchy serve` serves static files and mounts no route table,
# but a bin target that gains one would still get [] until this is measured.
#
# The record names the commit it was built from (git_sha = `git rev-parse HEAD`
# when the script runs), so regenerate it after a change to the CLI surface.
# A snapshot is committed ON TOP of the tree it measured, so its git_sha is the
# parent of the commit that adds it, never that commit itself: a file cannot
# name the commit that contains it. Determinism: `--twice` builds once, writes
# two snapshots and compares them byte for byte (output determinism of one build,
# not build reproducibility).
#
# REFUSALS (non-zero exit, message on stderr): a missing tool (any of the
# external commands the script runs); an empty sha256; a tracked or
# untracked change in the git tree (the record names HEAD, so HEAD must be what
# was built; the snapshot file itself is exempt); a target that does not build
# or whose executable path is not executable;
# an empty `--version`; a `--help` that exits non-zero; zero bin targets; a
# line count that differs from the target count; `--twice` snapshots that
# differ. scripts/binary_snapshot_test.sh has one row per refusal.
#
#   bash scripts/binary_snapshot.sh            # write evidence/binary/snapshot.jsonl
#   bash scripts/binary_snapshot.sh FILE       # write FILE instead
#   bash scripts/binary_snapshot.sh --twice    # determinism check, writes nothing
#   bash scripts/binary_snapshot.sh --self-test  # offline self-test, writes nothing
#
# Env: SNAPSHOT_PROFILE (default release), SNAPSHOT_MAX_DEPTH (default 4),
# SNAPSHOT_TIMEOUT (seconds per --help/--version call, default 20),
# SNAPSHOT_MCP_TIMEOUT (the `mcp` call, default 30).
set -euo pipefail
export LC_ALL=C

SELF_TEST_TMP=""

run_self_test() {
    local script_path real_jq repo out_jsonl rc out_val
    script_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
    real_jq="$(command -v jq)" || { printf 'FAIL: jq required for --self-test\n' >&2; exit 1; }

    SELF_TEST_TMP="$(mktemp -d)"
    trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

    mkdir -p "$SELF_TEST_TMP/stub"
    cat > "$SELF_TEST_TMP/stub/cargo" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
if [ "$1" = metadata ]; then
    jq -nc --arg r "$FAKE_ROOT" --argjson n "${FAKE_BINS:-1}" \
        '{packages: [{name: "demo", targets: ([range($n) as $i | {name: "t\($i)", kind: ["bin"], src_path: "\($r)/src/t\($i).rs", "required-features": []}])}]}'
else
    t=""
    while [ $# -gt 0 ]; do
        if [ "$1" = --bin ]; then t="$2"; fi
        shift
    done
    e="$FAKE_ROOT/fakebin/$t"
    jq -nc --arg t "$t" --arg e "$e" '{reason: "compiler-artifact", target: {name: $t}, executable: $e}'
fi
STUB
    cat > "$SELF_TEST_TMP/stub/fakebin" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
case "$*" in
--version)
    if [ "${FAKE_NOVER:-0}" != 1 ]; then printf 'demo 1.0.0\n'; fi
    exit 0
    ;;
--help)
    extra=""
    if [ "${FAKE_NONDET:-0}" = 1 ]; then
        n=$(($(cat "$FAKE_ROOT.counter" 2>/dev/null || echo 0) + 1))
        printf '%s\n' "$n" > "$FAKE_ROOT.counter"
        extra="      --opt-$n  nondeterministic"
    fi
    printf '%s\n' 'Usage: demo [OPTIONS] <FILE> [COMMAND]' '' 'Commands:' \
        '  run   Run a file' \
        '  help  Print this message or the help of the given subcommand(s)' '' \
        'Arguments:' '  <FILE>  Input file' '' \
        'Options:' '  -v, --verbose  Verbose output' '  -h, --help     Print help' \
        '  -V, --version  Print version' "$extra"
    exit "${FAKE_HELPRC:-0}"
    ;;
*--help)
    printf 'Usage: demo %s [OPTIONS]\n\nOptions:\n  -h, --help  Print help\n' "${*% --help}"
    exit 0
    ;;
esac
STUB
    chmod +x "$SELF_TEST_TMP/stub/cargo" "$SELF_TEST_TMP/stub/fakebin"

    repo="$SELF_TEST_TMP/repo"
    mkdir -p "$repo/scripts" "$repo/fakebin" "$repo/src"
    cp "$script_path" "$repo/scripts/binary_snapshot.sh"
    : > "$repo/Cargo.toml"
    cp "$SELF_TEST_TMP/stub/fakebin" "$repo/fakebin/t0"
    chmod +x "$repo/fakebin/t0"
    git -C "$repo" init -q
    git -C "$repo" add -A
    git -C "$repo" -c user.name=test -c user.email=test@example.com -c core.hooksPath=/dev/null -c commit.gpgsign=false commit -qm init

    # 1. Positive control: clean stubbed repo emits valid binary-snapshot/v1 JSONL
    out_jsonl="$SELF_TEST_TMP/out.jsonl"
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" bash "$repo/scripts/binary_snapshot.sh" "$out_jsonl" 2>&1)" || rc=$?
    if [ "$rc" -ne 0 ] || [ ! -s "$out_jsonl" ]; then
        printf 'FAIL: positive snapshot control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi
    if ! "$real_jq" -es '
        length == 1
        and .[0].schema == "binary-snapshot/v1"
        and .[0].package == "demo"
        and .[0].target == "t0"
        and .[0].name == "t0"
        and .[0].src_path == "src/t0.rs"
        and (.[0].git_sha | length) == 40
        and .[0].version == "demo 1.0.0"
        and (.[0].version_sha256 | length) == 64
        and (.[0].binary_sha256 | length) == 64
        and (.[0].help_sha256 | length) == 64
        and .[0].help_exit == 0
        and .[0].commands == ["run"]
        and .[0].options == ["--verbose"]
        and .[0].positionals == ["FILE"]
        and .[0].routes == []
        and .[0].tools == []
    ' "$out_jsonl" >/dev/null; then
        printf 'FAIL: positive snapshot schema/keys mismatch: %s\n' "$(cat "$out_jsonl")" >&2
        exit 1
    fi

    # 2. Positive control: --twice determinism passes
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" bash "$repo/scripts/binary_snapshot.sh" --twice 2>&1)" || rc=$?
    if [ "$rc" -ne 0 ] || [[ "$out_val" != *"DETERMINISTIC: two snapshots byte-identical (1 lines)."* ]]; then
        printf 'FAIL: positive --twice control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 3. Negative control: missing required tool refusal
    mkdir -p "$SELF_TEST_TMP/path-no-jq"
    cp "$SELF_TEST_TMP/stub/cargo" "$SELF_TEST_TMP/path-no-jq/cargo"
    local req_tool req_bin
    for req_tool in dirname basename git sha256sum timeout awk grep sort cut install mktemp cmp diff head tail mkdir mv rm; do
        req_bin="$(command -v "$req_tool")"
        if [ -x "$req_bin" ]; then
            ln -sf "$req_bin" "$SELF_TEST_TMP/path-no-jq/$req_tool"
        fi
    done
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/path-no-jq" FAKE_ROOT="$repo" "$(command -v bash)" "$repo/scripts/binary_snapshot.sh" "$SELF_TEST_TMP/miss.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -ne 1 ] || [[ "$out_val" != *"FAIL: jq missing"* ]] || [[ "$out_val" == *"command not found"* ]]; then
        printf 'FAIL: missing tool control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 4. Negative control: dirty git tree refusal
    printf 'dirty\n' > "$repo/stray.txt"
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" bash "$repo/scripts/binary_snapshot.sh" "$SELF_TEST_TMP/dirty.jsonl" 2>&1)" || rc=$?
    rm -f "$repo/stray.txt"
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"git tree is dirty"* ]]; then
        printf 'FAIL: dirty git tree control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 5. Negative control (anti-vacuity): zero bin targets refused
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" FAKE_BINS=0 bash "$repo/scripts/binary_snapshot.sh" "$SELF_TEST_TMP/zero.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"0 bin targets"* ]]; then
        printf 'FAIL: zero bin targets control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 6. Negative control: empty --version refused
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" FAKE_NOVER=1 bash "$repo/scripts/binary_snapshot.sh" "$SELF_TEST_TMP/nover.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"printed nothing"* ]] || [[ "$out_val" != *"--version"* ]]; then
        printf 'FAIL: empty --version control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 7. Negative control: non-zero --help refused
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" FAKE_HELPRC=3 bash "$repo/scripts/binary_snapshot.sh" "$SELF_TEST_TMP/badhelp.jsonl" 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"--help exited 3"* ]]; then
        printf 'FAIL: non-zero --help control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    # 8. Negative control: --twice mismatch refused
    rc=0
    out_val="$(env PATH="$SELF_TEST_TMP/stub:$PATH" FAKE_ROOT="$repo" FAKE_NONDET=1 bash "$repo/scripts/binary_snapshot.sh" --twice 2>&1)" || rc=$?
    if [ "$rc" -eq 0 ] || [[ "$out_val" != *"NON-DETERMINISTIC"* ]]; then
        printf 'FAIL: --twice mismatch control failed: rc=%s out=[%s]\n' "$rc" "$out_val" >&2
        exit 1
    fi

    printf 'SELF-TEST OK: binary_snapshot.sh self-test passed\n'
    exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
    run_self_test
fi

REPO_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PROFILE="${SNAPSHOT_PROFILE:-release}"
MAX_DEPTH="${SNAPSHOT_MAX_DEPTH:-4}"
TMO="${SNAPSHOT_TIMEOUT:-20}"; MCP_TMO="${SNAPSHOT_MCP_TIMEOUT:-30}"

for tool in cargo jq git sha256sum timeout awk grep sort cut install mktemp basename dirname cmp diff head tail mkdir mv rm; do
    command -v "$tool" > /dev/null || { printf 'FAIL: %s missing\n' "$tool" >&2; exit 1; }
done

# The record names HEAD: refuse a tree that differs from it. The snapshot file
# itself is exempt (regenerating it must not need a clean-up first).
if [ -n "$(git -C "$REPO_ROOT" status --porcelain -- ':(exclude)evidence/binary/snapshot.jsonl')" ]; then
    printf 'FAIL: git tree is dirty; commit or stash first (the snapshot names HEAD)\n' >&2; exit 1
fi

# The helpers below run only inside $(...) or a process substitution, where bash
# (non-posix mode) clears errexit: a failed probe yields empty output, never an
# abort, so they carry no `|| true`.
# One subcommand block of `$@ --help`: "name<TAB>description", clap indent 2.
subcommands() {
    timeout "$TMO" "$@" --help 2>/dev/null | awk '
        /^[Cc]ommands:/ { inb=1; next }
        /^[A-Za-z]/     { inb=0 }
        inb && /^  [a-z][a-z0-9._-]*([[:space:]]|$)/ {
            n=$1; sub(/^  [^ ]+[ ]*/, ""); print n "\t" $0 }'
}

# $1 executable, $2 depth, $3.. command path. Prints command paths.
walk() {
    local exe="$1" depth="$2"; shift 2
    local sub desc kids usage
    [ "$depth" -gt "$MAX_DEPTH" ] && return 0
    while IFS=$'\t' read -r sub desc; do
        if [ "$sub" = help ] && [[ "$desc" == "Print this message or the help"* ]]; then
            continue
        fi
        kids=$(subcommands "$exe" "$@" "$sub" | grep -c .)
        if [ "$kids" -eq 0 ]; then
            printf '%s\n' "${*:+$* }$sub"
        else
            usage=$(timeout "$TMO" "$exe" "$@" "$sub" --help 2>/dev/null | grep -m1 '^Usage:')
            if [[ "$usage" == *"[COMMAND]"* ]]; then printf '%s\n' "${*:+$* }$sub"; fi
            walk "$exe" "$((depth + 1))" "$@" "$sub"
        fi
    done < <(subcommands "$exe" "$@")
}

options() {
    { timeout "$TMO" "$1" --help 2>/dev/null; } \
        | grep -oE '^ +(-[A-Za-z0-9], )?--[a-z0-9][a-z0-9-]*' \
        | grep -oE -- '--[a-z0-9][a-z0-9-]*' \
        | grep -vxE -- '--(help|version)'
}

positionals() {
    { timeout "$TMO" "$1" --help 2>/dev/null; } | awk '
        /^Arguments:/ { inb=1; next }
        /^[A-Za-z]/   { inb=0 }
        inb && /^  [<\[]/ { a=$1; gsub(/[<>\[\]]|\.\.\./, "", a); print a }'
}

# MCP tools, asked of the binary over stdio. A binary with no `mcp` command
# exposes none.
tools() {
    local exe="$1"
    walk "$exe" 1 | grep -x mcp > /dev/null || return 0   # no -q: grep must read all of walk (SIGPIPE + pipefail)
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"snapshot","version":"1"}}}' \
        '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
        '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
        | { timeout "$MCP_TMO" "$exe" mcp 2>/dev/null; } \
        | jq -r 'select(.id==2) | .result.tools[].name' 2>/dev/null
}

arr() { sort -u | jq -R . | jq -s .; }

# sha256 of stdin as 64 hex chars; an empty or short hash is a refusal.
sha256_of() {
    local h; h=$(sha256sum | cut -d' ' -f1)
    [ "${#h}" -eq 64 ] || { printf 'FAIL: sha256 empty or malformed\n' >&2; exit 1; }
    printf '%s' "$h"
}

# build_all: builds every bin target and prints "pkg<TAB>tgt<TAB>src<TAB>exe".
# Each target is copied out BEFORE the next build, so two targets sharing an
# executable name can never be hashed as one file.
build_all() {
    local stash="$1" pkg tgt src req exe feat i=0 dest
    cargo metadata --no-deps --format-version 1 --manifest-path "$REPO_ROOT/Cargo.toml" \
        | jq -r --arg r "$REPO_ROOT/" '.packages[] as $p | $p.targets[] | select(.kind | index("bin"))
              | [$p.name, .name, (.src_path | ltrimstr($r)), ((.["required-features"] // []) | join(","))] | @tsv' \
        | sort \
        | while IFS=$'\t' read -r pkg tgt src req; do
            feat=(); [ -n "$req" ] && feat=(--features "$req")
            exe=$(cargo build -p "$pkg" --bin "$tgt" "${feat[@]}" --profile "$PROFILE" \
                    --manifest-path "$REPO_ROOT/Cargo.toml" --message-format=json \
                | jq -r --arg t "$tgt" 'select(.reason=="compiler-artifact" and .target.name==$t and .executable) | .executable' \
                | tail -1)
            if [ ! -x "$exe" ]; then
                printf 'FAIL: %s/%s did not build\n' "$pkg" "$tgt" >&2; exit 1
            fi
            # numbered stash dirs: no metadata-derived string becomes a path
            i=$((i + 1)); dest="$stash/$i"
            mkdir -p "$dest"
            install "$exe" "$dest/"
            printf '%s\t%s\t%s\t%s\n' "$pkg" "$tgt" "$src" "$dest/${exe##*/}"
        done
}

# write_snapshot BUILT OUT: one line per built target.
write_snapshot() {
    local built="$1" out="$2" sha pkg tgt src exe ver help hrc tmp vs bs hs
    sha=$(git -C "$REPO_ROOT" rev-parse HEAD)
    tmp="$work/snap.tmp"
    while IFS=$'\t' read -r pkg tgt src exe; do
        ver=$(timeout "$TMO" "$exe" --version 2>/dev/null || true)
        hrc=0; help=$(timeout "$TMO" "$exe" --help 2>/dev/null) || hrc=$?
        [ -n "$ver" ] || { printf 'FAIL: %s/%s printed nothing for --version\n' "$pkg" "$tgt" >&2; exit 1; }
        [ "$hrc" -eq 0 ] || { printf 'FAIL: %s/%s --help exited %s\n' "$pkg" "$tgt" "$hrc" >&2; exit 1; }
        # plain assignments, so a failed or empty hash stops the script (set -e);
        # inside --arg "$(...)" it would be written as "" and exit 0.
        vs=$(printf '%s' "$ver" | sha256_of); bs=$(sha256_of < "$exe"); hs=$(printf '%s' "$help" | sha256_of)
        # help_exit is always 0: a non-zero --help exit is refused above
        jq -nc --arg package "$pkg" --arg target "$tgt" --arg name "$(basename "$exe")" --arg src "$src" \
            --arg sha "$sha" --arg ver "$ver" \
            --arg vs "$vs" --arg bs "$bs" --arg hs "$hs" \
            --argjson commands "$(walk "$exe" 1 | arr)" \
            --argjson options "$(options "$exe" | arr)" \
            --argjson positionals "$(positionals "$exe" | arr)" \
            --argjson routes '[]' \
            --argjson tools "$(tools "$exe" | arr)" \
            '{schema: "binary-snapshot/v1", package: $package, target: $target, name: $name, src_path: $src,
              git_sha: $sha, version: $ver, version_sha256: $vs, binary_sha256: $bs, help_sha256: $hs,
              help_exit: 0, commands: $commands, options: $options, positionals: $positionals,
              routes: $routes, tools: $tools}' >> "$tmp"
        printf '  snap  %s/%s\n' "$pkg" "$tgt" >&2
    done < "$built"
    mv -f "$tmp" "$out"
}

work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
build_all "$work/bin" > "$work/built"
n=$(grep -c . "$work/built" || true)
# Vacuity: a workspace that builds no bin target has nothing to snapshot, and a
# snapshot of zero lines is exactly what the gate refuses.
[ "$n" -ge 1 ] || { printf 'FAIL: cargo metadata listed 0 bin targets\n' >&2; exit 1; }

if [ "${1:-}" = "--twice" ]; then
    write_snapshot "$work/built" "$work/a"
    write_snapshot "$work/built" "$work/b"
    if cmp -s "$work/a" "$work/b"; then
        printf 'DETERMINISTIC: two snapshots byte-identical (%s lines).\n' "$(grep -c . "$work/a")"
        exit 0
    fi
    printf 'NON-DETERMINISTIC: snapshots differ.\n'; diff "$work/a" "$work/b" | head -20 || true
    exit 1
fi

out="${1:-$REPO_ROOT/evidence/binary/snapshot.jsonl}"
mkdir -p "$(dirname "$out")"
write_snapshot "$work/built" "$out"
[ "$(grep -c . "$out")" -eq "$n" ] || { printf 'FAIL: %s lines for %s targets\n' "$(grep -c . "$out")" "$n" >&2; exit 1; }
printf 'snapshot: %s bin target(s) -> %s (HEAD %s)\n' "$n" "${out#"$REPO_ROOT"/}" "$(git -C "$REPO_ROOT" rev-parse --short=9 HEAD)"
