# Engineering

How Familiar's own code is written. The first code sets the pattern for all code after it, so these hold in full from the first PR, and reviewers check every PR against them.

## The smallest thing that works

- Write the smallest thing that meets the issue's criteria, on the normal path of Rust and the crates in use. Add complexity only when a need is proven, and write the reason down.
- Handle the cases a real user reaches. A real user is an agent or a person running `fam` as the spec intends, or anything Security model treats as hostile, such as a repository. A hostile repository reaches a case through what a clone or an unpacked archive of it puts on disk, on a supported system with its default settings, and through what any of its code that `fam` runs does. For the repo's own checks and scripts, the real user is an agent or a person building Familiar.
- An unusual setup is a setting changed from its default, or a program outside the project changing the project during a run, other than the saves `fam dev` reloads on. Running `fam` as an administrator or as root is not an unusual setup. A case only an unusual setup reaches gets no code of its own, but input from it still never makes `fam` panic. Where the spec promises the case anyway, the spec holds, and making it a known limit is the maintainer's call.
- The default way to do a thing is how two or three established tools that do the same job do it, read in their source or docs. "The same job" is the test: writing a formatted source follows formatters such as rustfmt and gofmt, not an app's atomic file write. When they differ, the default is the plainest of their ways.
- Leaving the default takes a reason of Familiar's own: a promise in the spec that the default breaks for a case a real user reaches, a measured problem, or a failure of the default a real user reaches. A failure every established tool shares isn't one, and neither is "safer" alone. The issue names the way it leaves and what leaving costs in later code. A call that is costly to reverse is also recorded, as `AGENTS.md` says.
- A change from the default is the smallest that answers its reason. Rewriting a source is the pattern. It writes in place, as rustfmt and gofmt do. When the write fails it puts the old text back. rustfmt's way is plainer, but it leaves a failed write part written, which gofmt avoids. A crash, a kill, a failed put-back or a failure the system reports late can still leave the source part written, which the spec makes a known limit, so unlike gofmt it writes no backup file. It also refuses a source with another hard link, since the spec's guarantee 8 promises what gofmt doesn't, and an unpacked archive can hold such a link.
- These rules are for how `fam` is built. What the language is stays the spec's call.
- Replace, don't add beside. A good revision often takes something out. What a change makes needless comes out in the same PR, however old it is: code, a test helper, a doc line, or the fallback for a form that `fam` couldn't read until now.
- No new trait or generic with one implementation, and no layer with one caller, unless a test substitutes it.
- No placeholder code, and no fields, options or shapes for a stage or a surface that doesn't exist yet. The one exception is a shape the issue asks for, so a later stage doesn't have to undo the code.
- Follow the tree's pattern when the need is the same. Don't copy machinery, such as a trait, an option or a layer, that the new code has no use for.
- One implementation of each idea. Two clocks, two path readers or two ways to print a problem is a defect.

## Fixes

- Fix the cause, not the symptom, with the simplest change that does. When that change is big, it is still the fix.
- When the fix needs work the issue's criteria don't cover, stop. Park the issue with `needs-maintainer`, and say in a comment what the fix needs. The main session doesn't widen the criteria to cover it. Touching a module the issue doesn't name does not by itself outgrow the issue.
- A separate defect gets its own issue when a real user reaches it, or when input makes `fam` panic. Never patch around it in the meantime.
- A cause in the repo is fixed, never worked around, so no comment explains a workaround.
- A bug outside the repo, such as one in the toolchain, a crate, a tool or the platform, is worked around in one wrapper. Its comment names the bug and links the upstream issue. When there is none, it links the upstream code at fault, or the docs it breaks, and the PR says so. Filing one is the maintainer's call. A `debt` issue takes the wrapper out, and its trigger is the upstream fix.
- Documented behavior of any of these is not a bug. Code that handles it is ordinary code, with no wrapper and no `debt` issue.

## One owner per invariant

- Each invariant lives in the strongest place that can hold it: a type first, then one check at the boundary where data comes in. Make an invalid state impossible to build where that stays simple.
- Test that the owner holds it, and add no second guard elsewhere.
- No error handling for a case that can't happen. When a type can't say so, write `expect` with a message naming why, under `#[expect(clippy::expect_used, reason = "...")]`. Never `unwrap`. Tests may use either.
- Input never makes `fam` panic. On anything that came from outside, no `expect`, `panic!`, indexing, slicing or arithmetic that can fail: return a problem, a tool error or a fault instead.

## Shape

- Each component is a private module. Items are `pub(crate)` across components and `pub` only at the crate's edge.
- Nothing recurses on the native stack over input-shaped data, `Drop` included, unless its depth is bounded. Walk deep trees and values with an explicit stack.
- Time and memory grow in step with the size of the source, so a search stops at the end of the text it is about, and a new loop over input has a test in `tests/fam/attacks.rs` that a slow one fails.
- Text that the design allows and `fam` doesn't read yet is never called wrong: its problem says that `fam` doesn't read it yet.
- Output never depends on hash order, directory listing order or the platform. Sort, or use an ordered collection.

## Dependencies

- Few dependencies. Prefer the standard library where a few lines do.
- Take a crate for a solved problem with a standard answer, such as HTTP, regular expressions or Unicode tables. Build what Familiar defines itself: the tree, the checker, the machine, problems. A guarantee that rests on a crate gets its own test here.

## Names, comments and errors

- Plain names, in `GLOSSARY.md`'s words. No prefixes such as `Fam`; module paths already say where a name lives.
- A comment says what the code can't: a non-obvious why, an invariant, or a caller's contract. When a better name would say it, the name says it.
- The crate roots and each `pub` item get a one-line contract, with any section clippy asks for, such as `# Panics`. Any other item, a field or a variant included, gets a doc comment only when its name and signature would leave a caller guessing.
- A doc comment never restates its item's name or signature, and a `//` comment never restates the code beside it. Neither restates a rule `dev/design.md` already holds: it keeps only what the design doesn't say. Each sentence is held to this on its own.
- A doc comment that is also a description in `schemas/check.schema.json` stays, since the schema's readers can't see the code.
- A test's doc comment, when it has one, is one line.
- No issue numbers from this repo, stage numbers or narration.
- A tool error says what to do next. A problem's reason and fixes follow the spec.

## Scope

- Every criterion has a failing test in its own PR, at a level that exists today. Only an extra level, such as the ways-in conformance suite, moves to the issue that builds its harness, with a note there and under "Not verified" in the PR.
- When a decision settles, update every doc it touches in the same PR. Never leave a stale doc beside a new one.

## Tooling

- Each script in `scripts/` and `.claude/hooks/` opens with a short note: what it does, what a pass and a failure look like, and what an agent must never do with it.
