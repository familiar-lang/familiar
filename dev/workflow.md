# Workflow

How a stage goes from the build sequence to merged code. The sequence and each stage's task plan live in the workbench, `../.workbench/familiar/`, and the paths below under `plan/` and `stages/` are there. Issues, PRs and the code live here.

## Roles

Docs name roles, not models, since models change fast. `../.workbench/familiar/machine.md` says which model fills each role today, and gives the commands that run the reviews and the workbench scripts. Every review and ledger line names the real model it used.

- Writer: a frontier coding model. It writes task plans, code and tests.
- Fresh reviewer: a frontier coding model, which may be the writer's. Each PR, plan, guess check and simplify angle gets a new agent that has seen none of the writing.
- Lead reviewer: the strongest model available, never a model that wrote the work, the simplify changes included. It gives the last read and rules on disputed findings.
- Cross-provider reviewer: the strongest model from a different provider than the writer, at its highest reasoning setting. It catches what one provider's models miss together.
- Collector: a fast model for search, fetch and lists. It cites sources and says NOT FOUND rather than guess.
- The main session routes, runs the gate, makes the simplify changes, adjudicates and records, in a context apart from the writer's. Each session's first ledger line names the main session's model.

## A stage

1. Read, in order:
    - "Rules every stage keeps", at the head of `plan/sequence/stages.md`
    - the stage's own section there
    - the stage's rows, which `plan/sequence/scripts/stage_pack.py` writes to `stages/<stage>/rows.txt`
    - `dev/architecture.md` for the code's layout
    - `plan/sequence/decisions.md`, where the stage pins output
    - the design lines those cite
2. The writer writes the task plan in `stages/<stage>/plan.md`, against the code as it is: small tasks, each with its failing test first, exact files and commands. It follows the stage's "For the task plan" line or says why not.
3. The plan is reviewed before any code, as Reviews says.
4. Open the stage's epic, holding the stage's goal and end program in the glossary's words with the design sections as its source, and one issue per task from `.github/ISSUE_TEMPLATE/work-item.md`. A shape the stage asks for, such as one table of problem codes, goes in the issue as a criterion, so reviewers can see it. Run the guess check of "An issue" on each issue. Then add the issues to the Queue in order.
5. Build each issue as below. The stage is done when its end program runs as the stage says, and stays in the repo green from then on.
6. At the stage's close:
    - Fix or delete stale docs, and cut files over budget.
    - Find the mistakes that happened twice in the stage's accepted review findings, reverts and the maintainer's corrections, which the ledger records as they come. Two count as one mistake when one fix would have stopped both. Also find each rule that changed twice. Fix each at the highest level that works: the design, then a type, then a check, then a test. Prose comes last, with the reason in the ledger. A change to `dev/design.md` is the maintainer's call. A fix too big for the close PR becomes an issue.
    - Recheck each upstream ignore (`dev/testing.md`).
    - Check `debt` triggers, a wrapper's upstream fix included, and look for tests that cannot fail.
    - Write the close brief, one page, in `stages/<stage>/close-brief.md`. It sets the stage's goal against what shipped and what its end program showed when run. It names the calls agents made on their own, and each new pattern, dependency, wrapper and upstream ignore, with one file that shows it. It names any noisy check, for the maintainer to keep, weaken or retire.
    - The maintainer picks one file from the brief, and the main session walks through it with them. The next stage starts after that, unless the maintainer says to go on.

## Issues and the queue

- Take the first open, unassigned item in the Queue that isn't labeled `needs-maintainer` or `parked`. Assign it when work starts: an assigned issue is in flight, and only the session that assigned it works it. Unassign it when you park it.
- Labels: `epic` for a stage, `debt` for deferred work with a `## Trigger` section, `needs-maintainer` for an item parked on a call, `parked` for one that waits on something else, `language` for a proposed change to the language.
- `Closes #n` in the PR closes the issue when it lands.

## An issue

- One branch and one PR per issue, named `<issue>-<slug>`, as in `12-check-reads-a-project`. Open the PR as a draft.
- Before the code, the guess check: a fresh reviewer reads only the issue, against the current tree, and lists what it would have to guess, with no verdict. The main session rules on each guess in the ledger and updates the issue. A guess that needs a product or spec call parks the issue for the maintainer. The guess check also runs each example of the behavior the issue changes against `main`'s `fam`, where each must show the old behavior, and lists one that doesn't with the guesses. It also searches the tracked files and open issues for the words of the behavior that changes, so the issue names each place to update. When the issue adds or changes a rule in `dev/design.md`, it names the one line that owns the rule. Every other line there that states the rule keeps only what is its own and points to the owner, as Reading CSV points to The tool for a near name. A guarantee in Security model or a definition in Terms still states the rule itself. A PR with no issue has no guess check.
- The writer writes the code, test first (`dev/testing.md`).
- When the gate is green on a change to product code, test code or a script, run a simplify pass on the diff. Four fresh reviewers read it, one angle each: reuse, simplification, efficiency, and whether each piece sits in the right place. They change nothing and give no verdict. The main session takes what makes the code plainer and makes those changes itself, and runs the gate again. It makes a change to a test seen red only as a respelling (`dev/testing.md`), and the next round's prompt names it. A change that only edits comments, renames or deletes gets no simplify pass. The ledger says what it left and why.
- Then the reviews, below. Mark the PR ready only when it would ship.

## Reviews

A PR and a stage's task plan are reviewed in the same two steps:

1. Early rounds. In the first round only the fresh reviewer reads the diff or plan. When it asks for changes and a round is left, the second round has two reads: the fresh reviewer reads the changed work against the first round's findings, and the cross-provider reviewer reads the whole of it cold. Through stage 1.08 there are up to two early rounds, since the early code is the pattern for the rest. Later stages get one.
2. The last read. The lead reviewer and the cross-provider reviewer read the finished work cold, each as a new agent. The lead reviewer must approve before a PR lands or a plan's issues open. When a PR changes code, both also answer: is this the code every later PR should copy?

A PR that changes only a check that the gate or CI runs, and the docs that describe it, gets one early round, read by both the fresh and the cross-provider reviewer, and no last read. A PR that only updates dependency versions gets no review: see "Commits and PRs". Every other PR gets both steps, and so does any PR that changes product code, test code, the spec or this page. For a change to the spec, the lead reviewer also does the security read of `dev/security-read.md`.

Keep each prompt in `stages/<stage>/reviews/`. Give reviewers the spec sections. For a PR, add the issue and the diff. For a plan, add the stage's section and rows. Never give them the author's reasoning. For the last read, and for the cross-provider reviewer in the second round, leave out the earlier reviews too. The squash takes the PR's title and body, so no review judges the wording of the branch's commit messages, though they stay public and keep `AGENTS.md`'s rules for public text. A PR outside a stage's issues counts as part of the stage being built.

A PR's prompt also lists what in the range bears on a check. Each reviewer says whether each is justified, and looks in the diff for any the list missed.

- each test, golden or schema file changed or deleted, not new ones
- each change to the lints in a `Cargo.toml`, or to `clippy.toml`, `deny.toml` or `.cargo/mutants.toml`
- each `#[expect]` or `#[allow]` added or changed, also inside `cfg_attr`
- each change to `AGENTS.md`, `CLAUDE.md` or `.claude/`
- each CI file or script added, changed or deleted

Each review is read-only, quotes the lines it read, rates each finding critical, important or minor, lists what it couldn't verify, and ends with `Verdict: APPROVE` or `Verdict: CHANGES REQUIRED`. One whose findings are all minor ends with APPROVE. Every reviewer looks for:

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

When the last early round or the last read finds something, or the lead reviewer upholds a finding: the main session checks a minor fix against its finding. An important or critical fix goes back to the reviewer that raised it, which reads the fix and not the whole work again. A finding still open after that parks the work for the maintainer.

After the last read, every change but a fix for a minor finding also goes to the lead reviewer, such as an important fix, a fix for red CI or a rebase with conflicts. The lead reviewer ends each ruling and each check with a verdict, so its approval covers what lands. A new last read never replaces one that asked for changes.

The PR's reviews table shows each reviewer's last verdict and the range it covers, with no lead row when there was no last read. A change that no reviewer read, such as a fix for a minor finding, is named under "Not verified".

These are the review steps for each task. A skill's own per-task reviews don't run on top of them.

## The ledger

`stages/<stage>/ledger.md` gets one line per event, and ends with `Next:`.

```text
- Dispatch: task 3 writer, <model>. Why: the brief names every interface.
- Task 3: fresh reviewer <model> APPROVE, cross-provider <model> CHANGES REQUIRED (2 Important). Early round 2 of 2.
- Ruling: problem codes are four digits. Reason: the design fixes FAM0031. If wrong: a rename across goldens, hours.
- Correction: the maintainer asked for <what>. Changed: <what>.
Next: task 4 on branch 14-unknown-command-names-nearest.
```

## Commits and PRs

- Conventional Commits, `type(scope): imperative description`, with a body that says why. A scope names one component: `problems`, `project`, `syntax`, `fmt`, `values`, `checker`, `compiler`, `vm`, `request`, `routes`, `serving`, `test-runner`, `facts`, `cli`, matched to the module names once they exist. Also `design` for the spec, `ci` and `deps`. A change to docs, scripts or the whole repo takes no scope.
- Squash merge only. The PR title and body become the commit on `main`, so write them as one, from `.github/pull_request_template.md`. Edit the body down before landing: the Evidence line, one line per new test and one per new check stay, and the full failing output moves to a PR comment.
- Rebase onto `main`, never merge `main` in. Use `--force-with-lease` only on your own branch.
- Land with `bash scripts/ship.sh <pr>`, never a raw `gh pr merge`. Its header says what it checks and what it refuses.
- `main` takes changes only through a PR. Nobody bypasses that, people included.
- A dependency PR needs no issue. Its body is rewritten from the template.
- Dependabot opens one PR a month for each entry in `.github/dependabot.yml`. A session that finds one open reads the release notes and the lock diff, takes its commit onto a branch of its own, and opens a PR with a body from the template. The copy has two reasons: CodeQL's default setup doesn't analyze a commit Dependabot pushes, so `scripts/ship.sh` refuses its PR, and Dependabot's text isn't ours to edit. Land the new PR through `ship.sh` once CI passes, and close Dependabot's with a link to it. An update that needs a code change, or brings in a crate that owns a layer, is parked for the maintainer instead.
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
