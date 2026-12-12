What changed and why, in plain prose. This body becomes the commit on `main`.

## Reviews

| Reviewer | Range | Verdict |
| --- | --- | --- |
| Fresh: <model> | abc123..def456 | APPROVE |
| Cross-provider: <model> | abc123..def456 | APPROVE |
| Lead: <model> | abc123..def456 | APPROVE |

Red first: each new test, and the run that showed it failing.

Evidence: the `fam` command run as a user would and what it showed, with the full output and the diff of any file written in a PR comment (`dev/testing.md`). Or "Covered by `tests/fam/`." or "No user-visible change."

Gate green at <sha>: <n> tests.

Not verified: what wasn't run or tried, such as a platform, or "nothing".

Closes #N
