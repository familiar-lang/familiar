# 0004 JSON report format

- Status: Decided, 2026-12-27
- Decider: the maintainer for what changes `formatVersion`, and the stage 1.04 plan review for the rest

## Context

A command that reports takes `--json`, its one machine-readable form (The tool in `dev/design.md`). Agents and CI steps read these reports with programs of their own, so they need to know what holds in every report, and which changes a later `fam` may bring. Each format has a schema file in [schemas/](../../schemas/), which says what each field holds. This record gives the rules that the formats share.

## Decision

### How a report is written

- A report is one JSON object on one line, with one LF at its end. That LF is its only line break. U+2028 and U+2029 in a text stand as they are, and some programs that read by line split there too.
- Its keys are in `camelCase` and in a fixed order, `formatVersion` and `positionEncoding` first.
- `problems` and `tests` are empty lists when the run found none. Anything else that isn't there is left out, and nothing is ever null.
- `fam test --json` leaves `tests` out only when a problem stopped the tests.
- Problems stand in the order of path, position and code. Two of one code at one place stand in the order they were found.
- A control character is always an escape. `serde_json` writes those of the C0 controls, and `fam` writes DEL and the C1 controls as `\u` and four lowercase hex digits, such as `\u007f`.
- A report doesn't name its command, and one from a `fam test --json` that a problem stopped may look just like one from `fam check --json`. So a reader knows the format only from the command it ran.
- A tool error is text on stderr, and stdout is empty. Only when stdout itself can't be written may it hold the start of a report, which doesn't parse.
- The schema file of a format is generated from the types that `fam` writes, and the tests check it.

### Project text

- Project text sits in fields that the schema marks `sourceText`. A `reason` is only `fam`'s own words.
- A name from the project that a problem's reason is about is in `names`. The reason holds `{0}` for the first, `{1}` for the second, and so on.
- Only a number in braces that has a name stands for one. Any other brace is a brace, and so is every brace in a problem with no `names`. `fam` never writes a `{0}` that stands for itself in a problem with a name.
- A name of more than 160 characters stands in `names` as its first 157 and `...`. A reader that needs the whole name takes it from the source, at `location` or at `see`. A path, the line in `formatted` and a test's name stand whole.
- Another place that a reason is about is in `see`, a location.
- A side of a comparison is a text that shows a value. A `Bool` and a `String` stand as code writes them, so a string has its quotes, and `\"` and `\\` for a `"` and a `\`. A control character in it has only the escape that JSON gives it, as in a name. A later `fam` may show a value of another type in a form of its own, and a long value in part. So a reader shows a side, and doesn't read the value back from it.

### What changes the version

Each format has its own `formatVersion`. It goes up only for a change that could break a reader that follows the current schema:

- a field removed or renamed, or its type or meaning changed
- a field that was always there made optional
- more values allowed in a field, such as a looser pattern or null
- a new value in a closed set, such as a schema `enum` or `const`
- a changed order of an array whose order the schema states
- a changed frame: one line and a final LF
- a changed `positionEncoding`

The rule counts from the first release. Until then the version stays 1, since no reader relies on a schema yet.

New fields at any level, new problem codes, new kinds of failure, and new wording of `title` and `reason` never change it. So no schema uses `additionalProperties: false`, and a set that may grow stays open in the schema, as `code` and `kind` are.

A reader ignores fields it doesn't know, accepts codes and kinds it doesn't know, and stops at a version it doesn't know.

## Reason

`fam` will gain fields, codes and kinds of failure with almost every release. If each of them changed the version, readers would stop for changes that don't touch them.

Project text may come from a hostile repository. Kept apart from `fam`'s own words and with its control characters escaped, it can't pass for a message of `fam`, and it can't drive the terminal that shows a report.

One object holds a whole run, so its problems and its results are read in one place, and a report that was cut short doesn't parse. `go test -json` prints an event for each step instead, which suits a run of minutes. JUnit XML, which CI systems read, keeps a check that didn't hold apart from a test that broke, and so does `kind`, so a CI step can convert one to the other.

## Cost if wrong

Hours before the first release. After it, a changed rule is a new version of every format it touches, and each agent and CI step that reads one stops until it is updated.

## Source

- The tool, Checking, and Extending Familiar, in `dev/design.md`
- https://github.com/golang/go/blob/go1.26.9/src/cmd/internal/test2json/test2json.go#L31-L42
- https://github.com/jenkinsci/xunit-plugin/blob/xunit-3.1.5/src/main/resources/org/jenkinsci/plugins/xunit/types/model/xsd/junit-10.xsd
