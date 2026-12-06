# Architecture

How Familiar's code is laid out.

## One package

- One package, `fam`: a library in `src/lib.rs` and a thin binary in `src/main.rs` that calls `fam::run`.
- `fam::run` is the only `pub` item. It reads the arguments, the current folder and the streams, and hands them to `cli`.
- Each component is a private module, `src/<module>.rs`. Across modules, items are `pub(crate)`.

## Modules

| Module | Owns |
| --- | --- |
| `cli` | The table of commands, reading the arguments, and running a command |
| `project` | Finding the project, and the one place that lists a folder |
| `problems` | Tool errors and their exit code, and escaping text for output |

## Calls run one way

- `cli` calls `project` and `problems`.
- `project` reports through `problems`.
- `problems` calls nothing.
- `fam::run` calls `cli`, and `problems` only when it can't read the current folder.

## Tests

- Unit tests sit in `src/<module>/tests.rs`, declared `#[cfg(test)] mod tests;`, so coverage counts product code only.
- Tests that run `fam` as a user does form one test crate, `tests/fam/`.
- `dev/testing.md` says where each test goes.
