#!/usr/bin/env bash
# Lands a reviewed pull request: bash scripts/ship.sh <pr>
#
# Marks the PR ready, waits for every check on its head commit, and squash
# merges with that commit pinned. A pass ends with the PR merged. A failure
# names the reason and leaves the PR open: an em dash in the title or body,
# no checks on the head commit, or a check that did not pass. A skipped,
# pending or cancelled check counts as not passed.
# Never land a PR before the reviews dev/workflow.md asks for, and never merge
# with a raw gh pr merge.
set -euo pipefail

pr="${1:?usage: bash scripts/ship.sh <pr>}"
fail() { echo "ship: $*" >&2; exit 1; }

head=$(gh pr view "$pr" --json headRefOid --jq .headRefOid)
text=$(gh pr view "$pr" --json title,body --jq '.title + "\n" + .body')
em_dash=$'\xe2\x80\x94'
if grep -qF "$em_dash" <<<"$text"; then
    fail "the title or body has an em dash. Use a comma, period or hyphen."
fi

gh pr ready "$pr"
# The watch's own exit code is not the verdict: the states below are.
gh pr checks "$pr" --watch --fail-fast >/dev/null 2>&1 || true
states=$(gh pr checks "$pr" --json bucket --jq '.[].bucket') ||
    fail "no checks on $head, or gh could not read them. Push again or check the CI workflow."
if grep -qvx pass <<<"$states"; then
    fail "a check on $head did not pass. See: gh pr checks $pr"
fi

gh pr merge "$pr" --squash --match-head-commit "$head"
