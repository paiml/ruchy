#!/usr/bin/env bash
set -euo pipefail

# Script to publish Ruchy to crates.io (AT MOST once/day) with mandatory pre-release learning.
# Usage: ./scripts/publish-crates.sh [--dry-run]

GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m'

DRY_RUN=""
if [ "${1:-}" = "--dry-run" ]; then
    DRY_RUN="--dry-run"
    echo -e "${YELLOW}Running in dry-run mode${NC}"
fi

VER=$(awk -F'"' '/^version = "/ { print $2; exit }' Cargo.toml)
if [ -z "$VER" ]; then
    echo -e "${RED}Error: cannot parse version from Cargo.toml${NC}" >&2
    exit 1
fi

echo -e "${GREEN}Publishing Ruchy v${VER} to crates.io${NC}"
echo "================================"

if ! cargo login --help >/dev/null 2>&1; then
    echo -e "${RED}Error: cargo not found${NC}" >&2
    exit 1
fi

if [ -z "${CARGO_REGISTRY_TOKEN:-}" ] && [ ! -f "$HOME/.cargo/credentials.toml" ]; then
    echo -e "${YELLOW}No crates.io token found.${NC}" >&2
    exit 1
fi

if [ -z "$DRY_RUN" ]; then
    if [ -n "$(git status --porcelain)" ]; then
        echo -e "${RED}Error: Working directory has uncommitted changes${NC}" >&2
        exit 1
    fi
    BRANCH=$(git rev-parse --abbrev-ref HEAD)
    if [ "$BRANCH" != "main" ]; then
        echo -e "${RED}Error: Must publish from main (current: $BRANCH)${NC}" >&2
        exit 1
    fi
    if ! grep -Fq "[$VER]" CHANGELOG.md; then
        echo -e "${RED}Error: CHANGELOG.md has no entry for [$VER]${NC}" >&2
        exit 1
    fi
    if [ -n "${HF_TOKEN:-}" ] && [ -n "${HF_REPO:-}" ] && ! command -v hf >/dev/null 2>&1; then
        echo -e "${RED}Error: HF_TOKEN/HF_REPO set but 'hf' CLI not installed${NC}" >&2
        exit 1
    fi
    bash "$(dirname "$0")/deploy-cadence-gate.sh"
fi

echo -e "\n${GREEN}Step 0: Pre-release self-play teaching/learning & HF bundle export${NC}"
echo "------------------------------------------------------------------"
LEARN_TMP=$(mktemp -d)
if [ -z "$LEARN_TMP" ] || [ "$LEARN_TMP" = "/" ]; then
    echo "Error: invalid temp dir" >&2
    exit 1
fi
trap 'if [ -n "${LEARN_TMP:-}" ] && [ "$LEARN_TMP" != "/" ]; then rm -rf "$LEARN_TMP"; fi' EXIT

cargo build --release --locked --target-dir "$LEARN_TMP/target" -q
RUCHY_BIN="$LEARN_TMP/target/release/ruchy"
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN -u HF_REPO "$RUCHY_BIN" lm --init "$LEARN_TMP/init.apr" --seed 42
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN -u HF_REPO "$RUCHY_BIN" lm --pretrain "$LEARN_TMP/init.apr" corpus --steps 32 --out "$LEARN_TMP/teacher.apr"
SP_OUT=$(env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN -u HF_REPO "$RUCHY_BIN" lm --self-play "$LEARN_TMP/init.apr" "$LEARN_TMP/teacher.apr" --rounds 6 --out "$LEARN_TMP/promoted.apr" --emit-dir "$LEARN_TMP/triples")
echo "$SP_OUT"
case "$SP_OUT" in
    *'"emitted_bundles":6'*) ;;
    *) echo -e "${RED}Error: self-play did not emit 6 bundles${NC}" >&2; exit 1 ;;
esac
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN -u HF_REPO "$RUCHY_BIN" policy --train "$LEARN_TMP/policy.apr" corpus/loop.ruchy
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN -u HF_REPO bash "$(dirname "$0")/export-hf-bundle.sh" --out "$LEARN_TMP/hf-bundle" --lm "$LEARN_TMP/promoted.apr" --policy "$LEARN_TMP/policy.apr" --triples "$LEARN_TMP/triples"

echo -e "\n${GREEN}Step 1: Publishing ruchy library${NC}"
echo "-----------------------------------"
cargo publish --locked --package ruchy $DRY_RUN

if [ -z "$DRY_RUN" ]; then
    echo -e "${YELLOW}Waiting for crates.io to index v${VER}...${NC}"
    sleep 30
    MAX_VER=$(curl -fsSL -A "ruchy-publish/5.0" https://crates.io/api/v1/crates/ruchy | awk -F'"' '/"max_version"/ { for (i=1; i<=NF; i++) if ($i=="max_version") { print $(i+2); exit } }')
    if [ "$MAX_VER" = "$VER" ]; then
        echo -e "${GREEN}✓ ruchy v${VER} live on crates.io!${NC}"
    else
        echo -e "${YELLOW}⚠ crates.io max_version=${MAX_VER:-unknown} (expected ${VER}; may still be indexing)${NC}"
    fi
    if [ -n "${HF_TOKEN:-}" ] && [ -n "${HF_REPO:-}" ]; then
        bash "$(dirname "$0")/export-hf-bundle.sh" --out "$LEARN_TMP/hf-bundle" --lm "$LEARN_TMP/promoted.apr" --policy "$LEARN_TMP/policy.apr" --triples "$LEARN_TMP/triples"
    fi
else
    echo -e "\n${GREEN}Dry run complete!${NC}"
fi
