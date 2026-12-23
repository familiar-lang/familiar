# Workflow

How a stage goes from the build sequence to merged code. The sequence and each stage's task plan live in the workbench, `../.workbench/familiar/`, and the paths below under `plan/` and `stages/` are there. Issues, PRs and the code live here.

## Roles

Docs name roles, not models, since models change fast. `../.workbench/familiar/machine.md` says which model fills each role today, and gives the commands that run the reviews and the workbench scripts. Every review and ledger line names the real model it used.

- Writer: a frontier coding model. It writes prototypes, task plans, issues, changes to the spec, code and tests.
- Fresh reviewer: a frontier coding model, which may be the writer's. Each PR, each step of a plan's or a spec PR's review, each guess check and each simplify angle gets a new agent that has seen none of the writing.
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
    - the open `debt` issues on anything the stage changes

    Then set the stage's size, with the reason in the ledger. A stage is full when it sets a shape that later stages copy, or adds code that reads or writes files, uses the network, or decides who may do what. It is light when it only adds more of a kind that is already there. In doubt it is full.
2. Find the spec's gaps before planning. For each form, command or request the stage adds, the writer tries the ways people really use it: other line breaks, comments, a last comma, a missing part, habits from other languages. In a full stage the writer tries them in a prototype, a copy of the repo in the workbench that is never pushed and goes no further than those tries need. In a light one the writer tries them by reading. What the spec doesn't answer goes to the maintainer in one message, or in one issue labeled `needs-maintainer` when the maintainer isn't there. Each question has a default and what established tools do. The answers land as one spec PR before the plan's first review. Every question put to the maintainer goes in the ledger with its answer, word for word.

    A question that comes up later, before the issues open, gets one test: does an issue of this stage depend on the answer? If not, it becomes a line in `plan/sequence/stages.md` at the stage that needs it, with no PR. If so, the plan uses the default, the maintainer is asked, and these answers land in one more spec PR before the issues open.
3. The writer writes the task plan in `stages/<stage>/plan.md`, against the code as it is. It holds what spans issues: the approach, the next best one and why not, how established tools do the job as a whole, how the parts fit together, the calls with their reasons, the order of the issues, and the rows each one covers. In a light stage it holds only the calls, the order and the rows. A light stage that turns out to set a shape, or whose approach a review changes, becomes full. It goes back to step 2 for its prototype, and takes a full stage's steps from there. When the last read is what finds it, the maintainer says which steps run again. The plan says what holds now, and what changed goes in the ledger. It follows the stage's "For the task plan" line or says why not. A full stage's plan gets its approach review next, as Reviews says.
4. The writer drafts the epic and its issues in `stages/<stage>/issues/`. In a full stage the writer first builds the prototype out, with one commit for each issue in order, and drafts each issue from its commit. The prototype stays in the workbench, as evidence and not code to copy: each issue's code is written new, test first.
    - The epic holds the stage's goal and end program in the glossary's words, with the design sections and their commit as its source, the rules every issue keeps, what the stage leaves out, and the issues in order. From then on that list is the order, and the order is deleted from the plan.
    - There is one issue for each entry in the plan's order, written from `.github/ISSUE_TEMPLATE/work-item.md`. It owns its behavior, messages, tests, names and beaten path, and the plan doesn't repeat them. A shape the stage asks for, such as one table of problem codes, goes in the issue as a criterion, so reviewers can see it. A spec PR's examples go under Tests in the issue that builds them.
    - The script that checks the issues passes before anyone reads them, and again before they open.
5. The epic, its issues and the plan are reviewed before the issues open, as Reviews says.
6. Open the epic and its issues, and add the issues to the Queue in order. From then on the text on GitHub is the one kept up.
7. Build each issue as below. The stage is done when its end program runs as the stage says, and stays in the repo green from then on.
8. At the stage's close:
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
- Before the code, the guess check: a fresh reviewer reads only the issue and its epic, against the current tree, and lists what it would have to guess, with no verdict. The main session rules on each guess in the ledger and updates the issue. A guess that needs a product or spec call parks the issue for the maintainer. The guess check also runs each example of the behavior the issue changes against `main`'s `fam`, where each must show the old behavior, and lists one that doesn't with the guesses. It also searches the tracked files and open issues for the words of the behavior that changes, so the issue names each place to update. When the issue adds or changes a rule in `dev/design.md`, it names the one line that owns the rule. Every other line there that states the rule keeps only what is its own and points to the owner, as Reading CSV points to The tool for a near name. A guarantee in Security model or a definition in Terms still states the rule itself. A spec PR and a PR with no issue have no guess check.
- The writer writes the code, test first (`dev/testing.md`).
- When the gate is green on a change to product code, test code or a script, run a simplify pass on the diff. Four fresh reviewers read it, one angle each: reuse, simplification, efficiency, and whether each piece sits in the right place. They change nothing and give no verdict. The main session takes what makes the code plainer and makes those changes itself, and runs the gate again. It makes a change to a test seen red only as a respelling (`dev/testing.md`), and the next round's prompt names it. A change that only edits comments, renames or deletes gets no simplify pass. The ledger says what it left and why.
- Then the reviews, below. Mark the PR ready only when it would ship.

## Reviews

Each review has one job, and its prompt says which.

### A stage's plan and issues

Each step has two readers from different providers, each a new agent. Both get the same questions and the same material, and neither sees the other's answer. In a full stage each also gets a build of the prototype to run.

1. Approach: a full stage's plan, before its issues are drafted. The fresh reviewer and the cross-provider reviewer each first read the stage's section, its rows and the spec, and write down how established tools do this job, from their source or docs, as "The smallest thing that works" in `dev/engineering.md` says. Only then does each read the plan and answer: is this the right way to build it?

    A plan whose approach changes before the last read starts again at this step, and takes the later steps again. The prototype first changes only as far as the new approach needs. The rest of it, and any drafted issues, change once this step is done. Correcting a part of the plan is no change of approach. A second change, or one that the last read asks for, goes to the maintainer, who also says which steps run again.
2. Details: the issues first, then the plan. The fresh reviewer and the cross-provider reviewer answer: Does it do what the spec says? Is each of the stage's rows covered by an issue, or named in what the stage leaves out? Would the issues together make the end program run? Could someone build each issue from the issue, its epic and the repo alone? Would a test catch a mistake? Do the issues fit together, so that each builds only on earlier ones, no two disagree, and none needs a call from the maintainer? In a light stage, does it set a shape after all?
3. The last read. The lead reviewer and the cross-provider reviewer answer: should every later stage copy the shape this sets? In a light stage the lead reviewer reads alone, and asks whether the stage keeps to the shape it adds to. The lead reviewer must approve before the issues open.

In the first two steps, when only one of the two readers asks for another approach, or both do and name different ones, the lead reviewer rules, as "Every review" says. A finding about behavior becomes an example under Tests in its issue, once that is drafted: the input and what `fam` gives for it, as a case file where one can hold it. In a full stage the example also runs on the prototype, red before the fix where the prototype has the fault, and green after. The main session checks each fix, and no reviewer reads one again before the last read.

### A spec PR

A spec PR changes the spec, and besides it only `GLOSSARY.md` and the docs that follow from the spec. Its body names the one line that owns each rule it adds or changes, as the guess check in "An issue" says. The writer also makes that check's search, so each doc and open issue that states the old rule is updated too. A PR that changes the spec and anything else, this page included, takes the steps of "Any other PR".

1. Is it clear? The main session writes a list of short examples from the change, each a source, a command or a request, with what each should give. It shows its answers to neither reader. The fresh reviewer and the cross-provider reviewer, both cold, each write down what the new words say about every example. Where an answer differs from the other reader's or from the main session's, the words change. When a reader misread words that are clear, the main session may rule so instead, quoting them. When its own answer was the mistake, it corrects the answer, with the reason in the ledger. Both readers also name any case a real user reaches that the words leave open, and search `dev/design.md` for lines that disagree. For an open case, ask as step 2 of "A stage" does: does an issue of this stage depend on the answer? If so, the maintainer is asked, and the answer goes in the same PR, with an example of its own for the last read. If not, it becomes a line in `plan/sequence/stages.md`. A change that no example can show, such as a moved line, gets no examples. The main session checks each fix.
2. The last read. The lead reviewer alone reads the final words, answers the same examples without seeing anyone's answers, and does the security read of `dev/security-read.md`. Then it opens the maintainer's answers, and says whether the change carries out each one and decides nothing else. The main session compares the lead reviewer's answers to the examples with its own. Where one differs, the words change, and the lead reviewer checks the change even after an APPROVE. The lead reviewer must approve before the PR lands.

### Any other PR

1. Early rounds. In the first round only the fresh reviewer reads the diff. When it asks for changes and a round is left, the second round has two reads: the fresh reviewer reads the changed work against the first round's findings, and the cross-provider reviewer reads the whole of it cold. Through stage 1.08 there are up to two early rounds, since the early code is the pattern for the rest. Later stages get one.
2. The last read. The lead reviewer and the cross-provider reviewer read the finished work cold, each as a new agent. The lead reviewer must approve before a PR lands. When a PR changes code, both also answer: is this the code every later PR should copy?

A PR that changes only a check that the gate or CI runs, and the docs that describe it, gets one early round, read by both the fresh and the cross-provider reviewer, and no last read. A PR that only updates dependency versions gets no review: see "Commits and PRs". Every other PR here gets both steps. So does one of those two kinds when it also changes product code, test code, the spec or this page. When a PR changes the spec, the lead reviewer also does the security read.

When the last early round or the last read finds something, or the lead reviewer upholds a finding: the main session checks a minor fix against its finding. An important or critical fix goes back to the reviewer that raised it, which reads the fix and not the whole work again. A finding still open after that parks the work for the maintainer.

### Every review

Keep each prompt in `stages/<stage>/reviews/`. Give reviewers the spec sections. For a PR, add the issue, its epic and the diff. For a spec PR, add the diff and the examples, and leave out the issue, which can hold the answers. Its lead reviewer also gets the maintainer's answers, word for word with their questions, and the PR's text, to open only after answering the examples. For a plan, add the stage's section and rows, and after the approach step its epic and issues. Never give them the author's reasoning beyond what the plan holds. Leave out the earlier reviews too in each step of a plan or a spec PR, in any last read, and for the cross-provider reviewer in a second round. The squash takes the PR's title and body, so no review judges the wording of the branch's commit messages, though they stay public and keep `AGENTS.md`'s rules for public text. A PR outside a stage's issues counts as part of the stage being built.

A PR's prompt also lists what in the range bears on a check. Each reviewer says whether each is justified, and looks in the diff for any the list missed.

- each test, golden or schema file changed or deleted, not new ones
- each change to the lints in a `Cargo.toml`, or to `clippy.toml`, `deny.toml` or `.cargo/mutants.toml`
- each `#[expect]` or `#[allow]` added or changed, also inside `cfg_attr`
- each change to `AGENTS.md`, `CLAUDE.md` or `.claude/`
- each CI file or script added, changed or deleted

Each review is read-only, quotes the lines it read, rates each finding critical, important or minor, and lists what it couldn't verify. It ends with `Verdict: APPROVE` or `Verdict: CHANGES REQUIRED`, except in the first step of a spec PR, which gives none. One whose findings are all minor ends with APPROVE. A plan's approach and the first step of a spec PR have their own questions. In every other review the reviewer looks for:

- behavior that differs from the cited spec sections
- tests that stay green when the rule they name breaks
- a rule, number or list that lives in two places
- acceptance criteria with no failing test behind them
- anything that breaks `dev/engineering.md`, above all code a stage doesn't need yet, code for a case no real user reaches, machinery with no reason, a fix that patches around a cause, any workaround that isn't in one wrapper for a bug outside the repo, and a way of doing something that differs from how established tools that do the same job do it, with no reason of Familiar's own
- code that is hard to read, badly organized, or unlike the patterns already in the tree with no reason given

The main session adjudicates a round's reviews together and checks every cited line before ruling: ACCEPT, ACCEPT-MOD, REJECT with evidence, DEBT with a trigger, or OWNER for the maintainer. The reviewer's rating stands. For a finding about behavior, the main session runs a failing test, a mutation or a command that shows it before ruling. A failing test that shows it is kept as the fix's red test. A run that doesn't show it is evidence for a REJECT. A finding no run here can show is judged on its cited lines.

A finding that asks for code or a test for a case names how a real user reaches that case, when that isn't plain. A main session that sees such a path itself may rule on it with that path. With no such path the finding needs no run and is REJECT, with that reason, even when a run shows the behavior. It doesn't widen the issue, and it becomes no DEBT and no follow-up issue. When the spec promises the case anyway, the ruling is OWNER, so the maintainer can make it a known limit. None of this covers a finding that input makes `fam` panic.

The writer, the fresh reviewer and the main session may all be one model. So on an important or critical finding, any finding on a change the main session made, or a finding that repeats one the main session set aside earlier, a REJECT, a DEBT, or an ACCEPT-MOD that drops part of it isn't final. The lead reviewer gets the finding as its reviewer wrote it, with the ruling and the reason, and rules on it. When the work has a last read, it rules right after that read. On a plan's approach, a split between its readers included, it rules at once, before anything more is drafted or changed, as an agent that doesn't give the last read. A finding it upholds is fixed like any other.

When a ruling changes what an issue asks for, or a name it uses, the main session updates the issue, whoever made the ruling.

After the last read, the main session checks the fix for a minor finding, and every other change also goes to the lead reviewer, such as an important fix, a fix for red CI or a rebase with conflicts. The lead reviewer ends each ruling and each check with a verdict, so its approval covers what lands. A new last read never replaces one that asked for changes. A finding still open after the lead reviewer's check parks the work for the maintainer.

The PR's reviews table shows each reviewer's last verdict and the range it covers, with no lead row when there was no last read. A spec PR's table has only the lead's row, and its body names the two models that read the examples. A change that no reviewer read, such as a fix for a minor finding, is named under "Not verified".

These are the review steps for each issue. A skill's own per-task reviews don't run on top of them.

## The ledger

`stages/<stage>/ledger.md` gets one line per event, and ends with `Next:`.

```text
- Dispatch: #13's writer, <model>. Why: the brief names every interface.
- #13: fresh reviewer <model> APPROVE, cross-provider <model> CHANGES REQUIRED (2 Important). Early round 2 of 2.
- Ruling: problem codes are four digits. Reason: the design fixes FAM0031. If wrong: a rename across goldens, hours.
- Correction: the maintainer asked for <what>. Changed: <what>.
Next: #14 on branch 14-unknown-command-names-nearest.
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
