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
| `cli` | The table of commands, the table of `fam`'s own options, and running a command: `check`, `test`, or `fmt`, which writes each source that isn't in the one format. One description of each command gives its help, the reading of its arguments and the errors for a wrong one. `cli` chooses by name the tests that run, and words the line for no match and the error for a form that can't run |
| `project` | Finding the project, reading `fam.project` and checking its `language` line, walking the project to read every source, keep its text and say whether all were read, giving the sources sorted by path, and rewriting a source in place. Reading judges a link by its name alone and never follows it. A write asks again whether each name on the source's path is a link. It holds the one function that lists a folder, the one that reads a file the listing found, and the one that writes a file. On Windows each of them opens the path in the form the system takes as written. It holds the limit on the size of a file `fam` reads or writes |
| `syntax` | Parsing a source into its syntax tree, a flat list of tokens and one of nodes, and the tree's readers. One of them is the walk, which gives every node and token in order. A reader that looks for a token looks only among the node's own, those in none of its children, through `Tree::own`, unless its doc comment says otherwise. It also has the one function that says how a line starts a declaration, the one that knows what a string says, the declaration keywords, the reserved words, the words that start header lines, the words that start a line of a test, and when text that isn't read goes on over the end of a line. Its lexer and its parser are private submodules, `src/syntax/lexer.rs` and `src/syntax/parser.rs` |
| `fmt` | The one format of a source, computed from its syntax tree. It turns the walk into a flat list of lines, each with its pieces, and one function prints them. The layout puts the spaces among the pieces. Only the printing writes a line break or an indentation. A source with a problem from parsing has no format, and `fmt::format` alone decides that. `fmt::rewrite` alone decides whether `fam fmt` writes a source, within `project`'s limit on size, and `fmt::check` gives the format problem of one it would write |
| `checker` | Names and types: the declared names against each other and against their style, the names of a file's tests against each other, what each function's signature says, the body of each function and test against the signatures, and the order of a test's lines. It keeps what each name and each call in a body means, so nothing after it works out a scope. What it finds is never a problem from parsing |
| `compiler` | Turning the tests and functions that its caller chooses, and each function that these reach through calls, into a `Program`. It reads their syntax trees and what the checker says that their names and calls mean, never a source's text, and knows no command. It alone knows which forms the machine can't run yet, and gives the first one as data |
| `machine` | The bytecode, which is a `Program` with its tests, its functions and their instructions, each beside its place in the source, and running a test. One loop runs a test and every function it calls, with the values and the open calls in lists of its own, so a call in Familiar code makes no call in Rust. It holds the limits on both lists. A `Program` borrows nothing from the sources and never changes, and a value borrows a string's text from it. So no struct that owns a `Program` also holds a machine or a value: those live in local variables, beside the `Program` or a borrow of it |
| `runner` | How a test ended, the lines that `fam test` prints for it, the lines below the tests, and the report of `fam test --json`. `schemas/test.schema.json` is generated from its report types |
| `problems` | The table of problem codes, problems and their locations, positions in a file and the byte order mark rule, the report of `fam check`, writing any report as JSON, tool errors and their exit code, writing a list of words or a count in a message, cutting a very long name, and escaping text for output. `dev/decisions/0004-json-report-format.md` has the rules of the JSON, and `schemas/check.schema.json` is generated from its report types |

## Calls run one way

- `cli` calls `project`, `syntax`, `fmt`, `checker`, `compiler`, `runner` and `problems`. For `fam check` and `fam test`, `cli` parses each source once and keeps every parse of the project for the run.
- `fmt` calls `syntax` and `problems`, and `project` only for the limit on size.
- `checker` calls `syntax` and `problems`.
- `compiler` calls `checker`, `machine` and `syntax`, and `problems` for a place in a source.
- `runner` calls `machine` and `problems`.
- `machine` calls only `problems`, for a place in a source.
- `project` and `syntax` report through `problems`.
- `problems` calls nothing.
- `fam::run` calls `cli`, and `problems` only when it can't read the current folder.
- `fuzz` calls `project`, `cli`, `syntax`, `problems`, `fmt`, `checker` and `compiler`. The `source` target calls `cli` for the half of a check that needs one source alone, and the checker itself. The `format` target reaches the formatter, and the `check` target reaches the checker, the compiler and the formatter.
- These arrows bind product code. The problem code examples in `src/problems/tests/` run the whole check through `cli`, and read each project through `project` to check the formatter's properties on it.

## Tests

`dev/testing.md` says where each test goes.
