# Familiar

A general-purpose programming language for code that agents write and people read. The command is `fam`, and source files end in `.fam`. It runs on Windows x64 and Linux x64.

Familiar is in early development.

- The spec: [dev/design.md](dev/design.md)
- How we build it: [AGENTS.md](AGENTS.md) and [dev/](dev/)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- Security: [SECURITY.md](SECURITY.md)

## Quick start

To try `fam`, install Rust with rustup and clone this repository. Then, from the repo's root:

```sh
cargo install --locked --path .
```

Make a folder for your project, with two files in it, both saved as UTF-8. `fam.project` names the language version:

```text
language 0.1
```

`hello.fam` is a source, with a function and a test of it:

```text
// Says hello.
function hello() -> String
{
    return "Hello, world"
}

test     "says hello" {
    expect hello() == "Hello, world"
}
```

In that folder, run:

```sh
fam check
```

It prints:

```text
no problems
```

If your editor saved `hello.fam` with CR LF line endings or without a final line break, `fam check` reports a format problem instead. Run `fam fmt`, which writes the file in the one format, then `fam check` again.

To run the test:

```sh
fam test
```

It prints:

```text
pass  hello.fam:7  says hello

1 test: 1 passed, 0 failed
caller refusals: 0 of 0 covered, 0 on routes and 0 in caller functions
checks of the caller: 0 of 0 make a difference
```

`fam test hello` runs only the tests whose name contains `hello`.

`fam check --json` and `fam test --json` print the report as one line of JSON, for a program to read, and [schemas/](schemas/) describes it.

`fam` doesn't read most of the language yet, so it can report problems in code the spec allows. So far it reads functions with parameters, tests of functions, `let`, `if` and `else`, `return`, `expect`, calls and comparisons, and the types `Bool`, `Int` and `String`, but not every form of them.

`fam test` can't run all of these yet: when a test it would run reaches a number, an `if`, a comparison with `<`, `<=`, `>` or `>=`, a string with a `{` in it, or a string with an escape other than `\"` or `\\`, it says so and runs no test.

`fam` also misses problems. For example, it doesn't check a value in a string yet: `"Hello, {name}"` gives no problem, even when nothing is named `name`.

`fam` can't tell a closed stdout from one that works. A command run with stdout closed prints nothing and exits as if it had printed: `fam fmt` still writes every file, and `fam check` keeps its exit code.

## Working on Familiar

To work on Familiar, install Rust with rustup. It picks up the pinned toolchain from `rust-toolchain.toml`. Then, from the repo's root:

```sh
cargo build --locked
bash scripts/gate.sh
```

The first builds `fam`. The second runs every check that runs locally. On Windows, run it in Git Bash.

Some tests need a certain setup. `dev/test-suites.md` says which.

## License

`MIT OR Apache-2.0`. Licensed under either of these, at your option:

- Apache License, Version 2.0, in [LICENSE-APACHE](LICENSE-APACHE)
- MIT license, in [LICENSE-MIT](LICENSE-MIT)
