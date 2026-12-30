---
name: Work item
about: One task, small enough for one PR
title: ""
labels: []
---

<!--
## Calls for the maintainer
Only when this issue needs a call from someone. Delete otherwise.
### 1. Short title
The question, in one or two plain lines.
- Default: what happens if you say yes, shown as an input and what `fam` does with it.
- Spec text: the exact new line, when the call changes `dev/design.md`.
- Why: one sentence.
- Change later: hours, or a rewrite.

Reply "1 yes, 2 yes" or say what to change.
-->

## Outcome

What a user of `fam` can do when this is done. One or two sentences.

## Acceptance criteria

1. A statement a failing test can be written from.

## Tests

The new tests.

## Frozen tests that change

Each frozen test and each golden that changes or goes, with its reason. "none" when none does.

## What goes

The code, test helpers and docs that this makes needless, which the same PR takes out. "none" when nothing is.

## Names other issues use

The modules and functions that a later issue builds on. "none" when there are none.

## Spec source

Sections of `dev/design.md` with the words that matter quoted, decision records, comment permalinks.

## Beaten path

How established tools that do the same job do it, as "The smallest thing that works" in `dev/engineering.md` asks, each with a link to its source line or docs at a fixed version. "none" when no tool does this job.

## Known limits

Cases this leaves as they are, each with its reason and the spec line that says so. "none" when there are none.

## Out of scope

## Depends on

none

## Open questions

none

## Size

Small enough for one PR. Say why.

<!--
## Trigger
For a `debt` issue only: the event that makes this worth doing, such as a third copy, an upstream release or a second flake.
-->
