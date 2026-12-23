# Changing the spec

A spec PR changes `dev/design.md`, and besides it only `GLOSSARY.md` and the docs that follow from the spec. A PR that changes the spec and anything else takes the steps of any other PR in `dev/workflow.md`. The roles, "Every review" and landing are there too. What a change to the spec needs from the maintainer is in `AGENTS.md`.

## One owner for each rule

When a PR or an issue adds or changes a rule in `dev/design.md`, its text names the one line that owns the rule. Every other line there that states the rule keeps only what is its own and points to the owner, as Reading CSV points to The tool for a near name. A guarantee in Security model or a definition in Terms still states the rule itself.

The writer searches the tracked files and the open issues for the words of the rule, so each doc and issue that states the old rule is updated too.

## The reviews of a spec PR

It has no guess check. Reviewers get the diff, the examples and the spec, and never the issue, which can hold the answers.

1. Is it clear? The main session writes a list of short examples from the change, each a source, a command or a request, with what each should give. It shows its answers to neither reader. The fresh reviewer and the cross-provider reviewer, both cold, each write down what the new words say about every example. They give no verdict.
    - Where an answer differs from the other reader's or from the main session's, the words change. When a reader misread words that are clear, the main session may rule so instead, quoting them. When its own answer was the mistake, it corrects the answer, with the reason in the ledger.
    - Both readers also name any case a real user reaches that the words leave open, and search `dev/design.md` for lines that disagree. For an open case, ask: does an issue of this stage depend on the answer? If so, the maintainer is asked, and the answer goes in the same PR, with an example of its own for the last read. If not, it becomes a line in the workbench's `plan/sequence/stages.md`.
    - A change that no example can show, such as a moved line, gets no examples. The main session checks each fix.
2. The last read. The lead reviewer alone reads the final words, answers the same examples without seeing anyone's answers, and does the security read of `dev/security-read.md`. Then it opens the PR's text and the maintainer's answers, word for word with their questions, and says whether the change carries out each one and decides nothing else. The main session compares the lead reviewer's answers to the examples with its own. Where one differs, the words change, and the lead reviewer checks the change even after an APPROVE. The lead reviewer must approve before the PR lands.

The PR's reviews table has only the lead's row, and its body names the two models that read the examples.
