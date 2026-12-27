#!/usr/bin/env bash
# Lands a reviewed pull request: bash scripts/ship.sh <pr>
#
# Checks the title and body, marks the PR ready, waits for every check on its
# head commit, and squash merges with that commit pinned. A pass ends with the
# PR merged. A failure names the reason and leaves the PR open, and one found
# in the title or body leaves a draft a draft: an em dash, a body that still
# holds a placeholder of the PR template, neither a fresh or lead row nor a
# `None:` line under `## Reviews`, a review row with a label that isn't the
# template's, no range or no verdict, a lead row that isn't APPROVE, a fresh
# row that asks for changes with no lead row, no gate line or one that doesn't
# name the head commit. Then no checks on the head commit, a check that did not
# pass, or no `CodeQL` or `mutants` check. A skipped, pending or cancelled check
# counts as not passed.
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
for placeholder in '<model>' 'abc123..def456' '| pending |' '<n> tests' 'Closes #N'; do
    if grep -qF -- "$placeholder" <<<"$text"; then
        fail "the body still holds the template's \`$placeholder\`. Fill it in."
    fi
done
reviews=$(sed -n '/^## Reviews[[:space:]]*$/,/^## /p' <<<"$text")
# Found by its header, since another table under the heading can hold anything.
table=$(sed -nE '/^\| *Reviewer *\|/,/^[[:space:]]*$/p' <<<"$reviews" | sed -E '1d; /^[-|:[:space:]]*$/d')
if ! grep -qE '^\| *(Fresh|Lead):' <<<"$table" && ! grep -q '^None:' <<<"$reviews"; then
    fail "no \`Fresh:\` or \`Lead:\` row under \`## Reviews\`. Fill in the template's table. When dev/workflow.md gives this PR no review, say why on a line that starts with \`None:\`."
fi
label='^\| *(Fresh|Cross-provider|Lead):'
# From the whole body, so that no review goes unread.
rows=$(grep -E "$label" <<<"$text") || true
if grep -qvE "$label"'[^|]*\| *[0-9a-f]{7,40}\.\.[0-9a-f]{7,40}[^|]*\| *(APPROVE|CHANGES REQUIRED)[^|]*\|[[:space:]]*$|^$' <<<"$table"$'\n'"$rows"; then
    fail "a row of the reviews table has a label that isn't the template's, no range or no verdict. Start each row with \`Fresh:\`, \`Cross-provider:\` or \`Lead:\`, and give the reviewer's last verdict and the range it covers."
fi
lead=$(grep -E '^\| *Lead:' <<<"$rows") || true
if [[ -n "$lead" ]] && grep -qvE '\| *APPROVE[^|]*\|[[:space:]]*$' <<<"$lead"; then
    fail "the lead reviewer hasn't approved. The lead must approve before a PR lands."
fi
if [[ -z "$lead" ]] && grep -qE '^\| *Fresh:.*\| *CHANGES REQUIRED[^|]*\|[[:space:]]*$' <<<"$rows"; then
    fail "the fresh reviewer asks for changes, and no \`Lead:\` row says that the lead ruled its findings out. Give the fix back to the fresh reviewer, or the finding to the lead."
fi
gate=$(sed -nE 's/^Gate green at ([0-9a-f]{7,40})(:|[[:space:]]|$).*/\1/p' <<<"$text")
if [[ -z "$gate" || "$head" != "$gate"* ]]; then
    fail "the body's gate line doesn't name the head commit, $head. Run the gate there and update the line."
fi

gh pr ready "$pr"
# The watch's own exit code is not the verdict: the states below are.
gh pr checks "$pr" --watch --fail-fast >/dev/null 2>&1 || true
states=$(gh pr checks "$pr" --json name,bucket --jq '.[] | .bucket + " " + .name') ||
    fail "no checks on $head, or gh could not read them. Push again or check the CI workflow."
if grep -qv '^pass ' <<<"$states"; then
    fail "a check on $head did not pass. See: gh pr checks $pr"
fi
# GitHub itself requires CI's other checks.
grep -qxF 'pass CodeQL' <<<"$states" ||
    fail "\`CodeQL\` hasn't started on $head. Run this again in a few minutes, or check its setup on GitHub."
for check in 'mutants (0)' 'mutants (1)' 'mutants (2)' 'mutants (3)'; do
    grep -qxF "pass $check" <<<"$states" ||
        fail "\`$check\` isn't among the checks on $head. Rebase if the PR conflicts with \`main\`. If not, .github/workflows/ci.yml and this script don't name the same \`mutants\` jobs."
done

gh pr merge "$pr" --squash --match-head-commit "$head"
