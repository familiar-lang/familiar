# Architecture

How Familiar's code is laid out.

## One package

- One package, `fam`: a library in `src/lib.rs` and a thin binary in `src/main.rs` that calls `fam::run`.
- `fam::run` reads the arguments, the current folder and the streams, and hands them to `cli`.
- The module `fuzz`, in `src/fuzz.rs`, is built only under `cfg(fuzzing)`. It holds one entry point for each fuzz target, and each target calls its own with raw bytes. The targets are one package in `fuzz/`, outside the product, with its own workspace and lock file.
- Each component is a private module, `src/<module>.rs`, except `fuzz`. Across modules, items are `pub(crate)`.

## Modules

| Module | Owns |
| --- | --- |
| `cli` | The table of commands and each table of options, `fam`'s and each command's, which help and the unknown-option messages are built from, reading the arguments, and running a command: `check`, or `fmt`, which writes each source that isn't in the one format |
| `project` | Finding the project, reading `fam.project` and checking its `language` line, walking the project to read every source, keep its text and say whether all were read, and rewriting a source in place. Reading judges a link by its name alone and never follows it. A write asks again whether each name on the source's path is a link. It holds the one function that lists a folder, the one that reads a file the listing found, and the one that writes a file. On Windows each of them opens the path in the form the system takes as written. It holds the limit on the size of a file `fam` reads or writes |
| `syntax` | Parsing a source into its syntax tree, a flat list of tokens and one of nodes, and the tree's readers. One of them is the walk, which gives every node and token in order. A reader that looks for a token looks among the node's own tokens, those in none of its children, through the one helper `Tree::own`. So it never takes a token of another node, and never searches past its own. Two readers may give a token of another node: `Tree::first_token`, since it gives the place where a node starts, and `Tree::code_before`, which only `syntax` uses, since it gives the last code before a token on its line. `Tree::may_hold_statement` asks about the node's whole text too, and whether the node stands where a statement starts. The one function that says how a line starts a declaration, the declaration keywords, the reserved words, the words that start header lines, and when text that isn't read goes on over the end of a line. Its lexer and its parser are private submodules, `src/syntax/lexer.rs` and `src/syntax/parser.rs` |
| `fmt` | The one format of a source, computed from its syntax tree. It turns the walk into a flat list of lines, each with its pieces, and one function prints them. The layout puts the spaces among the pieces. Only the printing writes a line break or an indentation. A source with a problem from parsing has no format, and `fmt::format` alone decides that. `fmt::rewrite` alone decides whether `fam fmt` writes a source, within `project`'s limit on size, and `fmt::check` gives the format problem of one it would write. The printing stops at the end of the line that takes the text past that limit, so such a text isn't whole, and `project::write` refuses it |
| `checker` | Names and types: which functions clash by name, whether a declared name has its style, whether each name a body uses is declared above its use in its block or one around it, whether one gets a new value, each function's signature, each body against the signatures, whether every path of a body ends, the two values of a comparison against each other, and whether the condition of an `if` is a `Bool`. What it finds is never a problem from parsing |
| `problems` | The table of problem codes, problems and their locations, positions in a file and the byte order mark rule, the report with its text and its JSON, tool errors and their exit code, writing a list of words or a count in a reason, and escaping text for output. `schemas/check.schema.json` is generated from its report types |

## Calls run one way

- `cli` calls `project`, `syntax`, `fmt`, `checker` and `problems`. For `fam check`, `cli` parses each source once and keeps every parse of the project for the run.
- `fmt` calls `syntax` and `problems`, and `project` only for the limit on size.
- `checker` calls `syntax` and `problems`.
- `project` and `syntax` report through `problems`.
- `problems` calls nothing.
- `fam::run` calls `cli`, and `problems` only when it can't read the current folder.
- `fuzz` calls `project`, `syntax`, `problems`, `fmt` and `checker`. The `source` target runs what `fam check` runs on a source, the `format` target reaches the formatter, and the `check` target reaches the checker and the formatter.
- These arrows bind product code. The problem code examples in `src/problems/tests/` run the whole check through `cli`, and read each project through `project` to check the formatter's properties on it.

## Tests

`dev/testing.md` says where each test goes.
