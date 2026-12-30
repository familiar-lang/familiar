# Workflow

How an issue becomes merged code. Planning and closing a stage is in `dev/planning.md`, and a PR that changes the spec in `dev/spec-changes.md`. Paths under `stages/` are in the workbench, `../.workbench/familiar/`. Its `machine.md` says which model fills each role and which commands make each step's prompt. Issues, PRs and the code live here.

## Roles

Docs name roles, not models, since models change fast. Every review names the real model it used.

- Writer: a frontier coding model. It writes prototypes, plans, issues, changes to the spec, code and tests.
- Fresh reviewer: a frontier coding model, which may be the writer's.
- Lead reviewer: the strongest model available, never a model that wrote the work, the simplify changes included. It gives the last read and rules on disputed findings.
- Cross-provider reviewer: the strongest model from a different provider than the writer, at its highest reasoning setting. It catches what one provider's models miss together. It reads each PR once.
- Collector: a fast model for search, fetch and lists. It cites sources and says NOT FOUND rather than guess.
- The main session routes, runs the gate, makes the simplify changes, adjudicates and records, in a context apart from the writer's.

Each cold read, guess check and simplify angle gets a new agent that has seen none of the writing. When a reviewer checks a fix, or reads changed work against earlier findings, it is an agent that gave an earlier read. The lead reviewer's rulings and checks after a last read go to the one that gave it.

## Issues and the queue

- Take the first open, unassigned item in the Queue that isn't labeled `needs-maintainer` or `parked`. Assign it when work starts: an assigned issue is in flight, and only the session that assigned it works it. Unassign it when you park it.
- Labels: `epic` for a stage, `debt` for deferred work with a `## Trigger` section, `needs-maintainer` for an item parked on a call, `parked` for one that waits on something else, `language` for a proposed change to the language.
- What a later issue needs to know from this one goes on that issue as a comment, or into its text when it changes what the issue asks for.

## An issue

One branch and one PR per issue, named `<issue>-<slug>`, as in `12-check-reads-a-project`. The steps, in order:

1. The guess check. A fresh reviewer reads only the issue and its epic, against the current tree, and lists what it would have to guess, with no verdict. It runs each example of the behavior the issue changes against `main`'s `fam`, where each must show the old behavior, and lists one that doesn't with the guesses. It also searches the tracked files and open issues for the words of the behavior that changes, so the issue names each place to update. It builds the issue in its own copy, which the writer never gets. The build shows what the text leaves open, what the change makes needless, and where the tree made it hard: code it had to copy, a special case, or a value passed through code with no use for it. An issue that changes a rule in `dev/design.md` also follows "One owner for each rule" in `dev/spec-changes.md`. The main session rules on each guess and updates the issue, which then names what goes. A guess that needs a product or spec call parks the issue for the maintainer. A PR with no issue has no guess check.
2. The code. The writer writes it, test first (`dev/testing.md`).
3. The simplify pass, when the gate is green on a change to product code, test code or a script. Four fresh reviewers read the diff, one angle each: what can come out, reuse, simplification with wasted work included, and whether each piece sits in the right place. The last one also reads each module the change touches whole, and says where the tree now holds one idea in two ways. They change nothing and give no verdict. The main session takes what makes the code plainer, makes those changes itself, and runs the gate again. It makes a change to a test seen red only as a respelling (`dev/testing.md`), and the next round's prompt names it. A change that only edits comments, renames or deletes gets no simplify pass.
4. The draft PR and its reviews, below.
5. Landing, as "Commits and PRs" says.

What could be plainer and isn't the PR's to change goes on the list in the workbench's `seams/seams.md`: what was needless or held in two ways before the change too, what needs more than a respelling of a frozen test that the issue doesn't name, and what the guess check found hard and the PR doesn't settle. What comes up a second time becomes an issue, or stays on the list with the reason it won't be fixed. For wrong behavior, "Fixes" in `dev/engineering.md` holds, and a review's finding still gets its ruling.

## Reviews

### Which reads a PR gets

1. Early rounds. The fresh reviewer reads the diff. When it asks for changes and a round is left, the second round has two reads: the same reviewer reads the changed work against its findings, and a new fresh reviewer reads the whole of it cold. Through stage 1.08 there are up to two early rounds, since the early code is the pattern for the rest. Later stages get one.
2. The last read. The lead reviewer and the cross-provider reviewer read the finished work cold. The lead reviewer must approve before a PR lands. When a PR changes code, both also answer: is this the code every later PR should copy?

- A PR that changes only a check that the gate or CI runs, and the docs that describe it, gets one early round, read by both the fresh and the cross-provider reviewer, and no last read.
- A PR that only updates dependency versions gets no review.
- A PR that changes the spec, and besides it only `GLOSSARY.md` and the docs that follow from the spec, takes the steps of `dev/spec-changes.md`. A page in `dev/` on how we work isn't one of those docs.
- Every other PR gets both steps. So does one of the first two kinds when it also changes product code, test code, the spec, this page, `dev/planning.md` or `dev/spec-changes.md`. When a PR changes the spec, the lead reviewer also does the security read of `dev/security-read.md`.

When the last early round or the last read finds something, or the lead reviewer upholds a finding: the main session checks a minor fix against its finding. An important or critical fix goes back to the reviewer that raised it, which reads the fix and not the whole work again. The cross-provider reviewer reads only once, so the lead reviewer checks the fix of a finding the cross-provider reviewer raised, or the fresh reviewer does when there is no last read. A finding still open after that parks the work for the maintainer.

A skill's own reviews don't run on top of these.

### Every review

Where `dev/planning.md` or `dev/spec-changes.md` says otherwise for its own reviews, that page holds.

Give a reviewer of a PR the issue, its epic, the diff and the spec sections. Never give it the author's reasoning. In the last read, and in a second round's cold read, leave out the earlier reviews too. Keep each prompt, report and ruling in `stages/<stage>/reviews/`, the guess check's and the simplify pass's too, with what was left and why. A PR outside a stage's issues counts as part of the stage being built. The squash takes the PR's title and body, so no review judges the wording of the branch's commit messages, though they stay public and keep `AGENTS.md`'s rules for public text.

A PR's prompt also lists what in the range bears on a check. Each reviewer says whether each is justified, and looks in the diff for any the list missed.

- each test, golden or schema file changed or deleted, not new ones
- each change to the lints in a `Cargo.toml`, or to `clippy.toml`, `deny.toml` or `.cargo/mutants.toml`
- each `#[expect]` or `#[allow]` added or changed, also inside `cfg_attr`
- each change to `AGENTS.md`, `CLAUDE.md` or `.claude/`
- each CI file or script added, changed or deleted

Each review is read-only, quotes the lines it read, rates each finding critical, important or minor, and lists what it couldn't verify. It ends with `Verdict: APPROVE` or `Verdict: CHANGES REQUIRED`. One whose findings are all minor ends with APPROVE. The reviewer looks for:

- behavior that differs from the cited spec sections
- tests that stay green when the rule they name breaks
- a rule, number or list that lives in two places
- acceptance criteria with no failing test behind them
- anything that breaks `dev/engineering.md`, above all code a stage doesn't need yet, code for a case no real user reaches, machinery with no reason, a fix that patches around a cause, any workaround that isn't in one wrapper for a bug outside the repo, and a way of doing something that differs from how established tools that do the same job do it, with no reason of Familiar's own
- code that is hard to read, badly organized, or unlike the patterns already in the tree with no reason given

The main session adjudicates a round's reviews together and checks every cited line before ruling: ACCEPT, ACCEPT-MOD, REJECT with evidence, DEBT with a trigger, or OWNER for the maintainer. The reviewer's rating stands. For a finding about behavior, the main session runs a failing test, a mutation or a command that shows it before ruling. A failing test that shows it is kept as the fix's red test. A run that doesn't show it is evidence for a REJECT. A finding no run here can show is judged on its cited lines.

A finding that asks for code or a test for a case names how a real user reaches that case, when that isn't plain. A main session that sees such a path itself may rule on it with that path. With no such path the finding needs no run and is REJECT, with that reason, even when a run shows the behavior. It doesn't widen the issue, and it becomes no DEBT and no follow-up issue. When the spec promises the case anyway, the ruling is OWNER, so the maintainer can make it a known limit. None of this covers a finding that input makes `fam` panic.

The writer, the fresh reviewer and the main session may all be one model. So on an important or critical finding, any finding on a change the main session made, or a finding that repeats one the main session set aside earlier, a REJECT, a DEBT, or an ACCEPT-MOD that drops part of it isn't final. The lead reviewer gets the finding as its reviewer wrote it, with the ruling and the reason, and rules on it. When the work has a last read, it rules right after that read. A finding it upholds is fixed like any other.

When a ruling changes what an issue asks for, or a name it uses, the main session updates the issue, whoever made the ruling.

After the last read, the main session checks the fix for a minor finding, and every other change also goes to the lead reviewer, such as an important fix, a fix for red CI or a rebase with conflicts. The lead reviewer ends each ruling and each check with a verdict, so its approval covers what lands. A new last read never replaces one that asked for changes. A finding still open after the lead reviewer's check parks the work for the maintainer.

The PR's reviews table shows each reviewer's last verdict and the range it covers. The lead reviewer has a row when it gave the last read, and also when it only ruled on a finding, which the row then says after the model's name. When such a ruling asks for a change, the lead checks the fix too. A second early round's two fresh reviewers get a row each. A change that no reviewer read, such as a fix for a minor finding, is named under "Not verified". A PR that gets no review has no table. Under `## Reviews` it has a line that starts with `None:` and says why.

## The ledger

`stages/<stage>/ledger.md` records what isn't on GitHub or in a review's file. One event is one line, of a sentence or two, and the last line starts with `Next:`. A session reads it when the one before stopped in the middle of an issue, while a stage is being planned, and at the stage's close.

```text
- Ruling: problem codes are four digits. Reason: the design fixes FAM0031. If wrong: a rename across goldens, hours.
- Correction: the maintainer asked for <what>. Changed: <what>.
- For the close: <a mistake that a review found, or that came twice>.
Next: #14, the second early round.
```

A question put to the maintainer goes in with its answer, word for word. So does a model that isn't its role's usual one, with the reason.

## Commits and PRs

- Conventional Commits, `type(scope): imperative description`, with a body that says why. A scope names one component: `problems`, `project`, `syntax`, `fmt`, `values`, `checker`, `compiler`, `machine`, `request`, `routes`, `serving`, `runner`, `facts`, `cli`, matched to the module names once they exist. Also `design` for the spec and `deps`. A change to docs, scripts, CI or the whole repo takes no scope.
- Squash merge only. The PR title and body become the commit on `main`, so write them as one, from `.github/pull_request_template.md`. Edit the body down before landing: the Evidence line, one line per new test and one per new check stay, and the full failing output, what `main` did and what each case gives move to a PR comment.
- Rebase onto `main`, never merge `main` in. Use `--force-with-lease` only on your own branch.
- `main` takes changes only through a PR. Nobody bypasses that, people included.
- Land with `bash scripts/ship.sh <pr>`, never a raw `gh pr merge`. Its header says what it checks and what it refuses.
- A dependency PR needs no issue. Its body is written from the template. A PR that Dependabot opened never lands itself: the head of `.github/dependabot.yml` says what to do with one.
- Parallel work goes in a git worktree beside the repo.
- No version bumps and no tags before the first release, `fam 0.1.0`. A stage's build is a commit.

## Unattended runs

A session that runs without the maintainer watching:

- pins its model
- proves success from records, such as the PR's reviews table and the CI run, never from an exit code alone
- fails closed and puts back what it changed
- holds a lock, with a timeout on each step and one on the whole run
- commits only the paths its task names
- sends one message to the maintainer at the end, whether it worked or not, by the channel its plan names
