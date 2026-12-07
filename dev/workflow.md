# Workflow

How a stage goes from the build sequence to merged code. The sequence and each stage's task plan live in the workbench, `../.workbench/familiar/`, and the paths below under `plan/` and `stages/` are there. Issues, PRs and the code live here.

## Roles

Docs name roles, not models, since models change fast. `../.workbench/familiar/machine.md` says which model fills each role today, and gives the commands that run the reviews and the workbench scripts. Every review and ledger line names the real model it used.

- Writer: a frontier coding model. It writes task plans, code and tests.
- Lead reviewer: the strongest model available, never the model that wrote the work.
- Cross-provider reviewer: the strongest model from a different provider than the writer, at its highest reasoning setting. It catches what one provider's models miss together.
- Collector: a fast model for search, fetch and lists. It cites sources and says NOT FOUND rather than guess.
- The main session routes, runs the gate, adjudicates and records, in a context apart from the writer's. Each session's first ledger line names the main session's model.

## A stage

1. Read, in order:
    - "Rules every stage keeps", at the head of `plan/sequence/stages.md`
    - the stage's own section there
    - the stage's rows, which `plan/sequence/scripts/stage_pack.py` writes to `stages/<stage>/rows.txt`
    - `dev/architecture.md` for the code's layout
    - `plan/sequence/decisions.md`, where the stage pins output
    - the design lines those cite
2. The writer writes the task plan in `stages/<stage>/plan.md`, against the code as it is: small tasks, each with its failing test first, exact files and commands. It follows the stage's "For the task plan" line or says why not.
3. Both reviewers read the plan before any code, cold. Adjudicate, then fix the plan.
4. Open the stage's epic, holding the stage's goal and end program in the glossary's words with the design sections as its source, and one issue per task from `.github/ISSUE_TEMPLATE/work-item.md`. A shape the stage asks for, such as one table of problem codes, goes in the issue as a criterion, so reviewers can see it. A fresh agent reads each issue and lists what it would have to guess. A guess that would change the code sends the issue back. Then add the issues to the Queue in order.
5. Build each issue as below. The stage is done when its end program runs as the stage says, and stays in the repo green from then on.
6. At the stage's close: move the `stage` line in `src/problems/examples-owed.txt` to the next stage, fix or delete stale docs, cut files over budget, turn a rule that changed twice into a check, check `debt` triggers, and look for tests that cannot fail.

## Issues and the queue

- Take the first open, unassigned item in the Queue that isn't labeled `needs-maintainer` or `parked`. Assign it when work starts: an assigned issue is in flight, and only the session that assigned it works it. Unassign it when you park it.
- Labels: `epic` for a stage, `debt` for deferred work with a `## Trigger` section, `needs-maintainer` for an item parked on a call, `parked` for one that waits on something else, `language` for a proposed change to the language.
- `Closes #n` in the PR closes the issue when it lands.

## An issue

- One branch and one PR per issue, named `<issue>-<slug>`, as in `12-check-reads-a-project`. Open the PR as a draft.
- The writer writes the code, test first (`dev/testing.md`).
- When the gate is green, run a simplify pass on the diff and take what makes the code plainer.
- Then the reviews, below. Mark the PR ready only when it would ship.

## Reviews

Every PR gets two reviews of the same range, one from each reviewer role, with the prompt kept in `stages/<stage>/reviews/`. Give reviewers the issue, the spec sections and the diff, never the author's reasoning.

Each review is read-only, quotes the lines it read, lists what it couldn't verify, and ends with `Verdict: APPROVE` or `Verdict: CHANGES REQUIRED`. Both look for:

- behavior that differs from the cited spec sections
- tests that stay green when the rule they name breaks
- a rule, number or list that lives in two places
- acceptance criteria with no failing test behind them
- anything that breaks `dev/engineering.md`, above all code a stage doesn't need yet and machinery with no reason
- code that is hard to read, badly organized, or unlike the patterns already in the tree with no reason given

The main session adjudicates both reviews together and checks every cited line before ruling: ACCEPT, ACCEPT-MOD, REJECT with evidence, DEBT with a trigger, or OWNER for the maintainer. A PR gets at most two rounds of review and fixes. In stages 1.01 to 1.08, every issue's PR also gets a final round from both reviewers on the finished diff, cold, even when the first round approved, asking one more question: is this the code every later PR should copy?

When a last round still finds something: the main session checks a minor fix against its finding. An important or critical fix goes back to the reviewer that raised it. A finding still open after that parks the PR for the maintainer. The reviews table shows each reviewer's last round, and a fix made after it is named under "Not verified".

These two reviews are the review steps for each task. A skill's own per-task reviews don't run on top of them.

## The ledger

`stages/<stage>/ledger.md` gets one line per event, and ends with `Next:`.

```text
- Dispatch: task 3 writer, <model>. Why: the brief names every interface.
- Task 3: lead reviewer <model> APPROVE, cross-provider <model> CHANGES REQUIRED (2 Important). Round 1 of 2.
- Ruling: problem codes are four digits. Reason: the design fixes FAM0031. If wrong: a rename across goldens, hours.
Next: task 4 on branch 14-unknown-command-names-nearest.
```

## Commits and PRs

- Conventional Commits, `type(scope): imperative description`, with a body that says why. A scope names one component: `problems`, `project`, `syntax`, `fmt`, `values`, `checker`, `compiler`, `vm`, `request`, `routes`, `serving`, `test-runner`, `facts`, `cli`, matched to the module names once they exist. Also `design` for the spec, `ci` and `deps`. A change to docs, scripts or the whole repo takes no scope.
- Squash merge only. The PR title and body become the commit on `main`, so write them as one, from `.github/pull_request_template.md`. Edit the body down before landing: one line per new test and per new check stays, and the full failing output moves to a PR comment.
- Rebase onto `main`, never merge `main` in. Use `--force-with-lease` only on your own branch.
- Land with `bash scripts/ship.sh <pr>`, never a raw `gh pr merge`. Its header says what it checks and what it refuses.
- `main` takes changes only through a PR. Nobody bypasses that, people included.
- A dependency PR needs no issue. Its body is rewritten from the template. It gets one round of the two reviews, and no final round.
- Parallel work goes in a git worktree beside the repo.
- No version bumps and no tags before the first release, `fam 0.1.0`. A stage's build is a commit.

## Unattended runs

A session that runs without the maintainer watching:

- pins its model
- proves success from records, such as the ledger and the CI run, never from an exit code alone
- fails closed and puts back what it changed
- holds a lock, with a timeout on each step and one on the whole run
- commits only the paths its task names
- sends one message to the maintainer at the end, whether it worked or not, by the channel its plan names
