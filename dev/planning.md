# Planning and closing a stage

A stage goes from the build sequence to open issues here, and each issue goes to merged code in `dev/workflow.md`. The roles, "Every review" and the ledger are there too. The sequence and each stage's plan live in the workbench, `../.workbench/familiar/`, and the paths below under `plan/` and `stages/` are there. Its `machine.md` gives the commands.

## A stage

1. Read, in order:
    - "Rules every stage keeps", at the head of `plan/sequence/stages.md`
    - the stage's own section there
    - the stage's rows, which `plan/sequence/scripts/stage_pack.py` writes to `stages/<stage>/rows.txt`
    - `dev/architecture.md` for the code's layout
    - `plan/sequence/decisions.md`, where the stage pins output
    - the design lines those cite
    - the open `debt` issues on anything the stage changes

    Then set the stage's size, with the reason in the ledger. A stage is full when it sets a shape that later stages copy, or adds code that writes files, uses the network, or decides who may do what. It is light when it only adds more of a kind that is already there. In doubt it is full.
2. Find the spec's gaps before planning. For each form, command or request the stage adds, the writer tries the ways people really use it: other line breaks, comments, a last comma, a missing part, habits from other languages. In a full stage the writer tries them in a prototype, a copy of the repo in the workbench that is never pushed and goes no further than those tries need. In a light one the writer tries them by reading. What the spec doesn't answer goes to the maintainer in one message, or in one issue labeled `needs-maintainer` when the maintainer isn't there. Each question has a default and what established tools do. The answers land as one spec PR (`dev/spec-changes.md`) before the plan's first review.

    A question that comes up later, before the issues open, gets one test: does an issue of this stage depend on the answer? If not, it becomes a line in `plan/sequence/stages.md` at the stage that needs it, with no PR. If so, the plan uses the default, the maintainer is asked, and these answers land in one more spec PR before the issues open.
3. The writer writes the plan in `stages/<stage>/plan.md`, against the code as it is. It holds what spans issues: the approach, the next best one and why not, how established tools do the job as a whole, how the parts fit together, the calls with their reasons, the order of the issues, and the rows each one covers. In a light stage it holds only the calls, the order and the rows. A light stage that turns out to set a shape, or whose approach a review changes, becomes full. It goes back to step 2 for its prototype, and takes a full stage's steps from there. When the last read is what finds it, the maintainer says which steps run again. The plan says what holds now, and what changed goes in the ledger. It follows the stage's "For the task plan" line or says why not. A full stage's plan gets its approach review next.
4. The writer drafts the epic and its issues in `stages/<stage>/issues/`. In a full stage the writer first builds the prototype out, with one commit for each issue in order, and drafts each issue from its commit. What a commit made needless goes in its draft under What goes. Where today's code made a commit hard goes in the plan, with an issue that changes that code first or the reason to leave it. The prototype stays in the workbench, as evidence and not code to copy: each issue's code is written new, test first.
    - The epic holds the stage's goal and end program in the glossary's words, with the design sections and their commit as its source, what it switches on, the part left for the close included, the rules every issue keeps, what the stage leaves out, and the issues in order. From then on that list is the order, and the order is deleted from the plan.
    - There is one issue for each entry in the plan's order, written from `.github/ISSUE_TEMPLATE/work-item.md`. It owns its behavior, messages, tests, names and beaten path, and the plan doesn't repeat them. A shape the stage or its plan asks for, such as one table of problem codes, goes in the issue as a criterion, so reviewers can see it. A spec PR's examples go under Tests in the issue that builds them.
    - The script that checks the issues passes before anyone reads them, and again before they open.
5. The epic, its issues and the plan are reviewed before the issues open, as below.
6. Open the epic and its issues, and add the issues to the Queue in order. From then on the text on GitHub is the one kept up.
7. Build each issue as `dev/workflow.md` says. The stage is done when its end program runs as the stage says, and stays in the repo green from then on.
8. Close the stage, as the last section says.

## The reviews of a plan and its issues

Each step has two readers from different providers, each a new agent. Both get the same questions and the same material: the stage's section and rows, the plan, the spec sections, and after the approach step the epic and issues. In a full stage each also gets a build of the prototype to run. Neither sees the other's answer, an earlier review, or the author's reasoning beyond what the plan holds.

1. Approach: a full stage's plan, before its issues are drafted. The fresh reviewer and the cross-provider reviewer each first read the stage's section, its rows and the spec, and write down how established tools do this job, from their source or docs, as "The smallest thing that works" in `dev/engineering.md` says. Only then does each read the plan and answer: is this the right way to build it? That is the whole question here, and not what "Every review" looks for.

    A plan whose approach changes before the last read starts again at this step, and takes the later steps again. The prototype first changes only as far as the new approach needs. The rest of it, and any drafted issues, change once this step is done. Correcting a part of the plan is no change of approach. A second change, or one that the last read asks for, goes to the maintainer, who also says which steps run again.
2. Details: the issues first, then the plan. The fresh reviewer and the cross-provider reviewer answer: Does it do what the spec says? Is each of the stage's rows covered by an issue, or named in what the stage leaves out? Would the issues together make the end program run? Could someone build each issue from the issue, its epic and the repo alone? Does an issue build each shape that the plan gives, and does that issue say so? Would a test catch a mistake? Do the issues fit together, so that each builds only on earlier ones, no two disagree, and none needs a call from the maintainer? In a light stage, does it set a shape after all?
3. The last read. The lead reviewer and the cross-provider reviewer answer: should every later stage copy the shape this sets? In a light stage the lead reviewer reads alone, and asks whether the stage keeps to the shape it adds to. The lead reviewer must approve before the issues open.

In the first two steps, when only one of the two readers asks for another approach, or both do and name different ones, the lead reviewer rules, as "Every review" in `dev/workflow.md` says, but at once, before anything more is drafted or changed, and as an agent that doesn't give the last read. It rules at once in the same way on any other finding on the approach that goes to it. A finding about behavior becomes an example under Tests in its issue, once that is drafted: the input and what `fam` gives for it, as a case file where one can hold it. In a full stage the example also runs on the prototype, red before the fix where the prototype has the fault, and green after. The main session checks each fix, and no reviewer reads one again before the last read.

## The close

- Do what the epic puts at the close, under Switches on.
- Fix or delete stale docs, and what no longer earns its place in the docs and the workbench's tools. Settle each line of the workbench's `tools/wanted.md`, where sessions note what a standard prompt or script lacked.
- Look at the whole. Four fresh reviewers read the product, its tests, the fuzz targets and the scripts, and no diff. They change nothing and give no verdict, and have one question each:
    - Where is one idea held in two ways, and do the seams between the modules still sit right?
    - Where did the code leave the stage's plan with no ruling? This one reads the plan and the ledger too.
    - What no longer earns its place in the code, such as what is there only for a form that `fam` reads by now?
    - What do the tests hold twice, and which of them no longer earn their place?

    Settle what they find, and each line of the list in the workbench's `seams/seams.md`: fixed, an issue, or kept with the reason it won't be fixed.
- Find the mistakes that happened twice in the stage's accepted review findings, reverts and the maintainer's corrections. Two count as one mistake when one fix would have stopped both. Also find each rule that changed twice. Fix each at the highest level that works: the design, then a type, then a check, then a test. Prose comes last, with the reason in the ledger. A change to `dev/design.md` is the maintainer's call.
- A fix or a cut too big for the close PR becomes an issue.
- Recheck each upstream ignore (`dev/testing.md`).
- Check `debt` triggers, a wrapper's upstream fix included, and look for tests that cannot fail.
- Write the close brief, one page, in `stages/<stage>/close-brief.md`. It sets the stage's goal against what shipped and what its end program showed when run. It names the calls agents made on their own, and each new pattern, dependency, wrapper and upstream ignore, with one file that shows it. It names any noisy check, for the maintainer to keep, weaken or retire. It gives the lines of Rust that the stage added and removed, in the product and in the tests apart. They are for the maintainer, and no agent gets them as a goal.
- The maintainer picks one file from the brief, and the main session walks through it with them. The next stage starts after that, unless the maintainer says to go on.
