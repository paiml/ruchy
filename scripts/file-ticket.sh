#!/bin/bash
# File a ruchy ticket complete: parent (sub-issue), parent's milestone, `triaged`.
# Refuses without a parent and at the open-ticket cap (50). ruchy#310.
#
# Usage: scripts/file-ticket.sh --parent N --title "T" --body-file F [--dry-run]
#
# GH-2: reads via GraphQL, writes via REST (gh issue create), and the
# sub-issue link is checked against the returned object, not the exit code.

set -euo pipefail

SELF_TEST_TMP=""

run_self_test() {
  local script_path body out_file err_file log_file rc out_val err_val
  script_path=$(realpath -- "$0")

  SELF_TEST_TMP=$(mktemp -d)
  trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

  mkdir -p "$SELF_TEST_TMP/bin"
  body="$SELF_TEST_TMP/body.md"
  printf '%s\n' "Synthetic ticket body" >"$body"
  out_file="$SELF_TEST_TMP/out"
  err_file="$SELF_TEST_TMP/err"
  log_file="$SELF_TEST_TMP/log"

  cat >"$SELF_TEST_TMP/bin/gh" <<'STUB'
#!/bin/bash
set -euo pipefail
printf '%s\n' "$*" >>"$STUB_LOG"
case "${1:-} ${2:-}" in
  "api graphql")
    q="$*"
    if [[ "$q" == *addSubIssue* ]]; then
      printf '{"data":{"addSubIssue":{"issue":{"number":%s}}}}\n' "${STUB_LINK_NUM:-310}"
    elif [[ "$q" == *"issue(number:"*"){id}"* ]]; then
      printf '%s\n' '{"data":{"repository":{"issue":{"id":"CHILD_ID"}}}}'
    else
      default_parent='{"id":"PARENT_ID","state":"OPEN","milestone":{"title":"v4.2"}}'
      parent="${STUB_PARENT:-$default_parent}"
      printf '{"data":{"repository":{"open":{"totalCount":%s},"parent":%s}}}\n' "${STUB_OPEN:-32}" "$parent"
    fi
    ;;
  "issue create")
    printf '%s\n' "https://github.com/paiml/ruchy/issues/999"
    ;;
  *)
    echo "stub gh: unexpected args: $*" >&2
    exit 99
    ;;
esac
STUB
  chmod +x "$SELF_TEST_TMP/bin/gh"

  # 1. Positive control: dry-run passes and does not invoke issue create
  rm -f "$log_file"
  rc=0
  STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "Dry run test" --body-file "$body" --dry-run \
    >"$out_file" 2>"$err_file" || rc=$?
  out_val=$(cat "$out_file")
  if [ "$rc" -ne 0 ] || [[ "$out_val" != *"would create:"* ]] || grep -q "issue create" "$log_file" 2>/dev/null; then
    echo "FAIL: dry-run control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 2. Positive control: happy-path create + sub-issue link
  rm -f "$log_file"
  rc=0
  STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "Happy path" --body-file "$body" \
    >"$out_file" 2>"$err_file" || rc=$?
  out_val=$(cat "$out_file")
  if [ "$rc" -ne 0 ] || [ "$out_val" != "https://github.com/paiml/ruchy/issues/999" ]; then
    echo "FAIL: happy path failed: rc=$rc stdout=[$out_val] stderr=[$(cat "$err_file")]" >&2
    exit 1
  fi
  if ! grep -q "issue create .*--label triaged --milestone v4.2" "$log_file"; then
    echo "FAIL: happy path missing --label triaged or --milestone" >&2
    exit 1
  fi
  if ! grep -q "addSubIssue" "$log_file"; then
    echo "FAIL: happy path missing addSubIssue call" >&2
    exit 1
  fi

  # 3. Negative control: missing --parent
  rc=0
  STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --title "No parent" --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"--parent N is required"* ]]; then
    echo "FAIL: missing --parent control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 4. Negative control: non-numeric --parent
  rc=0
  STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent abc --title "Bad parent" --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"--parent must be an issue number"* ]]; then
    echo "FAIL: non-numeric --parent control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 5. Negative control: missing --title
  rc=0
  STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"--title is required"* ]]; then
    echo "FAIL: missing --title control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 6. Negative control: unreadable --body-file
  rc=0
  STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "No body" --body-file "$SELF_TEST_TMP/nonexistent.md" \
    >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"--body-file must name a readable file"* ]]; then
    echo "FAIL: unreadable --body-file control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 7. Negative control: closed parent refusal
  rc=0
  STUB_PARENT='{"id":"P","state":"CLOSED","milestone":{"title":"v4.2"}}' \
    STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "Closed parent" --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"not OPEN"* ]]; then
    echo "FAIL: closed parent control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 8. Negative control: missing milestone refusal
  rc=0
  STUB_PARENT='{"id":"P","state":"OPEN","milestone":null}' \
    STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "No milestone" --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"no milestone to inherit"* ]]; then
    echo "FAIL: missing milestone control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 9. Negative control: open-count >= cap refusal
  rc=0
  STUB_OPEN=50 STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "Over cap" --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"cap is 50"* ]]; then
    echo "FAIL: cap refusal control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 10. Negative control: unconfirmed sub-issue link failure
  rc=0
  STUB_LINK_NUM=77 STUB_LOG="$log_file" PATH="$SELF_TEST_TMP/bin:$PATH" bash "$script_path" \
    --parent 310 --title "Bad link" --body-file "$body" >"$out_file" 2>"$err_file" || rc=$?
  err_val=$(cat "$err_file")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"link to #310 not confirmed"* ]]; then
    echo "FAIL: unconfirmed link control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  echo "SELF-TEST OK: file-ticket.sh self-test passed"
  exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
  run_self_test
fi

REPO="${RUCHY_REPO:-paiml/ruchy}"
CAP=50
PARENT="" TITLE="" BODY_FILE="" DRY=0

die() { echo "file-ticket: $*" >&2; exit 2; }

while [ $# -gt 0 ]; do
  case "$1" in
    --parent) PARENT="${2:-}"; shift 2 ;;
    --title) TITLE="${2:-}"; shift 2 ;;
    --body-file) BODY_FILE="${2:-}"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    *) die "unknown argument: $1" ;;
  esac
done

[ -n "$PARENT" ] || die "refused: --parent N is required (every new ticket is a sub-issue of a master or epic)"
[[ "$PARENT" =~ ^[0-9]+$ ]] || die "refused: --parent must be an issue number, got '$PARENT'"
[ -n "$TITLE" ] || die "refused: --title is required"
if [ -z "$BODY_FILE" ] || [ ! -r "$BODY_FILE" ]; then
  die "refused: --body-file must name a readable file"
fi

OWNER="${REPO%%/*}"
NAME="${REPO##*/}"

# One GraphQL read: open count, parent node id, parent milestone.
READ=$(gh api graphql -f query='
query($owner:String!,$name:String!,$parent:Int!){
  repository(owner:$owner,name:$name){
    open: issues(states:OPEN){totalCount}
    parent: issue(number:$parent){id state milestone{title}}
  }}' -F owner="$OWNER" -F name="$NAME" -F parent="$PARENT")

OPEN_COUNT=$(jq -r '.data.repository.open.totalCount' <<<"$READ")
PARENT_ID=$(jq -r '.data.repository.parent.id // empty' <<<"$READ")
PARENT_STATE=$(jq -r '.data.repository.parent.state // empty' <<<"$READ")
MILESTONE=$(jq -r '.data.repository.parent.milestone.title // empty' <<<"$READ")

[ -n "$PARENT_ID" ] || die "refused: parent #$PARENT not found in $REPO"
[ "$PARENT_STATE" = "OPEN" ] || die "refused: parent #$PARENT is $PARENT_STATE, not OPEN"
[ -n "$MILESTONE" ] || die "refused: parent #$PARENT has no milestone to inherit"
[ "$OPEN_COUNT" -lt "$CAP" ] || die "refused: $OPEN_COUNT open tickets, cap is $CAP; fold or close one first"

if [ "$DRY" = 1 ]; then
  echo "would create: gh issue create --repo $REPO --title \"$TITLE\" --body-file $BODY_FILE --label triaged --milestone \"$MILESTONE\""
  echo "would link: addSubIssue(issueId=<parent $PARENT>, subIssueId=<new>)"
  exit 0
fi

URL=$(gh issue create --repo "$REPO" --title "$TITLE" --body-file "$BODY_FILE" \
  --label triaged --milestone "$MILESTONE")
NEW=$(sed -E 's#.*/issues/([0-9]+).*#\1#' <<<"$URL")
[[ "$NEW" =~ ^[0-9]+$ ]] || die "created but could not read the new number from '$URL'"

CHILD_ID=$(gh api graphql -f query='
query($owner:String!,$name:String!,$n:Int!){
  repository(owner:$owner,name:$name){ issue(number:$n){id} }}' \
  -F owner="$OWNER" -F name="$NAME" -F n="$NEW" | jq -r '.data.repository.issue.id // empty')

LINKED=$(gh api graphql -f query='
mutation($p:ID!,$c:ID!){
  addSubIssue(input:{issueId:$p,subIssueId:$c}){ issue{ number } }}' \
  -F p="$PARENT_ID" -F c="$CHILD_ID" | jq -r '.data.addSubIssue.issue.number // empty')

[ "$LINKED" = "$PARENT" ] || die "created #$NEW but sub-issue link to #$PARENT not confirmed (got '${LINKED:-null}')"
echo "$URL"
