# Engineering

How Familiar's own code is written. The first code sets the pattern for all code after it, so these hold in full from the first PR, and reviewers check every PR against them.

## The smallest thing that works

- Write the smallest thing that meets the issue's criteria, on the normal path of Rust and the crates in use. Add complexity only when a need is proven, and write the reason down.
- A good revision often takes something out.
- No new trait or generic with one implementation, and no layer with one caller, unless a test substitutes it.
- No placeholder code, and no fields, options or shapes for a stage or a surface that doesn't exist yet. The one exception is a shape the issue asks for, so a later stage doesn't have to undo the code.
- Follow the tree's pattern when the need is the same. Don't copy machinery, such as a trait, an option or a layer, that the new code has no use for.
- One implementation of each idea. Two clocks, two path readers or two ways to print a problem is a defect.

## Fixes

- Fix the cause, not the symptom. Prefer the clean, simple fix. When the right fix is bigger, do it.
- When the right fix needs work the issue's criteria don't cover, stop. Park the issue with `needs-maintainer`, and say in a comment what the fix needs. Touching a module the issue doesn't name does not by itself outgrow the issue.
- Never patch around a cause. A separate defect can wait for its own issue. A patch around it until then is not allowed.
- A cause in the repo is fixed, never worked around, so no comment explains a workaround. When the cause is outside the repo, such as an upstream bug or a platform quirk, the workaround lives in one wrapper. Its comment names the cause and links the upstream issue, or the upstream docs or code when there is none. Filing one upstream is the maintainer's call: say in the PR that there is none. A `debt` issue whose trigger is the upstream change takes the wrapper out. Handling behavior that upstream documents is not a workaround.

## One owner per invariant

- Each invariant lives in the strongest place that can hold it: a type first, then one check at the boundary where data comes in. Make an invalid state impossible to build where that stays simple.
- Test that the owner holds it, and add no second guard elsewhere.
- No error handling for a case that can't happen. When a type can't say so, write `expect` with a message naming why, under `#[expect(clippy::expect_used, reason = "...")]`. Never `unwrap`. Tests may use either.
- Input never makes `fam` panic. On anything that came from outside, no `expect`, `panic!`, indexing, slicing or arithmetic that can fail: return a problem, a tool error or a fault instead.

## Shape

- Each component is a private module. Items are `pub(crate)` across components and `pub` only at the crate's edge.
- Nothing recurses on the native stack over input-shaped data, `Drop` included, unless its depth is bounded. Walk deep trees and values with an explicit stack.
- Output never depends on hash order, directory listing order or the platform. Sort, or use an ordered collection.

## Dependencies

- Few dependencies. Prefer the standard library where a few lines do.
- Take a crate for a solved problem with a standard answer, such as HTTP, regular expressions or Unicode tables. Build what Familiar defines itself: the tree, the checker, the machine, problems. A guarantee that rests on a crate gets its own test here.

## Names, comments and errors

- Plain names, in `GLOSSARY.md`'s words. No prefixes such as `Fam`; module paths already say where a name lives.
- Comments carry only the non-obvious why. Public items get a one-line contract. No issue numbers from this repo, stage numbers or narration.
- A tool error says what to do next. A problem's reason and fixes follow the spec.

## Scope

- Every criterion has a failing test in its own PR, at a level that exists today. Only an extra level, such as the hostile-repository suite or a fuzz target, moves to the issue that builds its harness, with a note there and under "Not verified" in the PR.
- When a decision settles, update every doc it touches in the same PR. Never leave a stale doc beside a new one.

## Tooling

- Each script in `scripts/` and `.claude/hooks/` opens with a short note: what it does, what a pass and a failure look like, and what an agent must never do with it.
