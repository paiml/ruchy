#!/usr/bin/env bash
set -euo pipefail

# Script to publish Ruchy to crates.io (AT MOST once/day) with mandatory pre-release
# learning, split Hugging Face Hub upload (BEFORE irreversible cargo publish),
# anonymous pinned-commit verification, and --resume-release <TAG> recovery.
# Usage: ./scripts/publish-crates.sh [--dry-run] [--resume-release <tag>] [--model-repo <r>] [--dataset-repo <r>]

GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m'

DRY_RUN=""
RESUME_RELEASE=""
MODEL_REPO="${HF_MODEL_REPO:-paiml/ruchy-lm}"
DATASET_REPO="${HF_DATASET_REPO:-paiml/ruchy-corpus}"
LEDGER_DIR="${HOME:-/tmp}/.cache/paiml"
LEDGER_PATH="${LEDGER_DIR}/deploy-cadence.json"

while [ "$#" -gt 0 ]; do
    case "$1" in
        --dry-run) DRY_RUN="--dry-run"; shift ;;
        --resume-release) RESUME_RELEASE="${2:-}"; shift 2 ;;
        --model-repo) MODEL_REPO="${2:-}"; shift 2 ;;
        --dataset-repo) DATASET_REPO="${2:-}"; shift 2 ;;
        -h|--help)
            echo "usage: $0 [--dry-run] [--resume-release <tag>] [--model-repo <repo>] [--dataset-repo <repo>]"
            exit 0
            ;;
        *) echo "publish-crates: unknown arg $1" >&2; exit 2 ;;
    esac
done

[ -n "$DRY_RUN" ] && echo -e "${YELLOW}Running in dry-run mode${NC}"

VER=$(awk -F'"' '/^version = "/ { print $2; exit }' Cargo.toml)
if [ -z "$VER" ]; then
    echo -e "${RED}Error: cannot parse version from Cargo.toml${NC}" >&2
    exit 1
fi
TAG="v${VER}"

echo -e "${GREEN}Publishing Ruchy ${TAG} to crates.io + HF Hub${NC}"
echo "============================================="

if ! cargo login --help >/dev/null 2>&1; then
    echo -e "${RED}Error: cargo not found${NC}" >&2
    exit 1
fi

if [ -z "${CARGO_REGISTRY_TOKEN:-}" ] && [ ! -f "$HOME/.cargo/credentials.toml" ]; then
    echo -e "${YELLOW}No crates.io token found.${NC}" >&2
    exit 1
fi

SCRIPT_DIR="$(dirname "$0")"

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
    # Step 0a: Remote-first 24h cadence gate (crates.io + HF repos)
    RUCHY_GATE_BIN="${RUCHY:-ruchy}"
    if [ -n "$RESUME_RELEASE" ]; then
        "$RUCHY_GATE_BIN" run "${SCRIPT_DIR}/deploy-cadence-gate.ruchy" -- --resume-release "$RESUME_RELEASE" --ledger "$LEDGER_PATH"
    elif [ -n "${HF_TOKEN:-}" ]; then
        "$RUCHY_GATE_BIN" run "${SCRIPT_DIR}/deploy-cadence-gate.ruchy" -- --check-hf --hf-model-repo "$MODEL_REPO" --hf-dataset-repo "$DATASET_REPO" --ledger "$LEDGER_PATH"
    else
        "$RUCHY_GATE_BIN" run "${SCRIPT_DIR}/deploy-cadence-gate.ruchy" -- --ledger "$LEDGER_PATH"
    fi
    # Step 0b: Live HF whoami-v2 auth check BEFORE irreversible cargo publish (Opus #4)
    if [ -n "${HF_TOKEN:-}" ]; then
        curl -fsSL -H "Authorization: Bearer ${HF_TOKEN}" "https://huggingface.co/api/whoami-v2" >/dev/null || {
            echo -e "${RED}Error: HF_TOKEN failed live whoami-v2 auth check${NC}" >&2
            exit 1
        }
    fi
fi

echo -e "\n${GREEN}Step 1: Pre-release self-play teaching/learning & clean HF bundle export${NC}"
echo "------------------------------------------------------------------------"
LEARN_TMP=$(mktemp -d)
if [ -z "$LEARN_TMP" ] || [ "$LEARN_TMP" = "/" ]; then
    echo "Error: invalid temp dir" >&2
    exit 1
fi
trap 'if [ -n "${LEARN_TMP:-}" ] && [ "$LEARN_TMP" != "/" ]; then rm -rf "$LEARN_TMP"; fi' EXIT

cargo build --release --locked --target-dir "$LEARN_TMP/target" -q
RUCHY_BIN="$LEARN_TMP/target/release/ruchy"
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN "$RUCHY_BIN" lm --init "$LEARN_TMP/init.apr" --seed 42
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN "$RUCHY_BIN" lm --pretrain "$LEARN_TMP/init.apr" corpus --steps 32 --out "$LEARN_TMP/teacher.apr"
SP_OUT=$(env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN "$RUCHY_BIN" lm --self-play "$LEARN_TMP/init.apr" "$LEARN_TMP/teacher.apr" --rounds 6 --out "$LEARN_TMP/promoted.apr" --emit-dir "$LEARN_TMP/triples")
echo "$SP_OUT"
case "$SP_OUT" in
    *'"emitted_bundles":6'*) ;;
    *) echo -e "${RED}Error: self-play did not emit 6 bundles${NC}" >&2; exit 1 ;;
esac
env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN "$RUCHY_BIN" policy --train "$LEARN_TMP/policy.apr" corpus/loop.ruchy
bash "${SCRIPT_DIR}/export-hf-bundle.sh" --self-test

if [ -z "$DRY_RUN" ] && [ -n "${HF_TOKEN:-}" ]; then
    mkdir -p "$LEDGER_DIR"
    now_ep=$(date -u +%s) # bashrs disable-line=DET002 (release ledger wall-clock timestamp)
    printf '{"last_epoch":%s,"in_progress_tag":"%s"}\n' "$now_ep" "$TAG" > "$LEDGER_PATH"
    echo -e "\n${GREEN}Step 2: Split HF Hub upload + anonymous sha256sum -c verification (BEFORE cargo publish)${NC}"
    echo "------------------------------------------------------------------------------------------"
    RUCHY="$RUCHY_BIN" bash "${SCRIPT_DIR}/export-hf-bundle.sh" \
        --out "$LEARN_TMP/hf-bundle" \
        --lm "$LEARN_TMP/promoted.apr" \
        --policy "$LEARN_TMP/policy.apr" \
        --triples "$LEARN_TMP/triples" \
        --model-repo "$MODEL_REPO" \
        --dataset-repo "$DATASET_REPO"
else
    env -u CARGO_REGISTRY_TOKEN -u HF_TOKEN RUCHY="$RUCHY_BIN" bash "${SCRIPT_DIR}/export-hf-bundle.sh" \
        --out "$LEARN_TMP/hf-bundle" \
        --lm "$LEARN_TMP/promoted.apr" \
        --policy "$LEARN_TMP/policy.apr" \
        --triples "$LEARN_TMP/triples"
fi

echo -e "\n${GREEN}Step 3: Publishing ruchy library to crates.io${NC}"
echo "---------------------------------------------"
cargo publish --locked --package ruchy $DRY_RUN

if [ -z "$DRY_RUN" ]; then
    mkdir -p "$LEDGER_DIR"
    done_ep=$(date -u +%s) # bashrs disable-line=DET002 (release ledger wall-clock timestamp)
    printf '{"last_epoch":%s,"in_progress_tag":""}\n' "$done_ep" > "$LEDGER_PATH"
    echo -e "${YELLOW}Waiting for crates.io to index v${VER}...${NC}"
    sleep 30
    MAX_VER=$(curl -fsSL -A "ruchy-publish/5.1" https://crates.io/api/v1/crates/ruchy | awk -F'"' '/"max_version"/ { for (i=1; i<=NF; i++) if ($i=="max_version") { print $(i+2); exit } }')
    if [ "$MAX_VER" = "$VER" ]; then
        echo -e "${GREEN}✓ ruchy v${VER} live on crates.io!${NC}"
    else
        echo -e "${YELLOW}⚠ crates.io max_version=${MAX_VER:-unknown} (expected ${VER}; may still be indexing)${NC}"
    fi
else
    echo -e "\n${GREEN}Dry run complete!${NC}"
fi
