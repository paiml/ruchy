#!/bin/bash
# File a ruchy ticket complete: parent (sub-issue), parent's milestone, `triaged`.
# Refuses without a parent and at the open-ticket cap (50). ruchy#310.
#
# Usage: scripts/file-ticket.sh --parent N --title "T" --body-file F [--dry-run]
#
# GH-2: reads via GraphQL, writes via REST (gh issue create), and the
# sub-issue link is checked against the returned object, not the exit code.

set -euo pipefail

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
