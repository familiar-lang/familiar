What changed and why, in plain prose. This body becomes the commit on `main`. What `main` did and what each case gives stand in the comment with the runs, not here.

## Reviews

| Reviewer | Range | Verdict |
| --- | --- | --- |
| Fresh: <model> | abc123..def456 | pending |
| Cross-provider: <model> | abc123..def456 | pending |
| Lead: <model> | abc123..def456 | pending |

Red first: each new test, and the run that showed it failing.

Evidence: what was run and what it showed (`dev/testing.md`). Or "Covered by `tests/fam/`." or "No user-visible change."

Gate green at <sha>: <n> tests.

Not verified: what wasn't run or tried, such as a platform, or "nothing".

Closes #N
