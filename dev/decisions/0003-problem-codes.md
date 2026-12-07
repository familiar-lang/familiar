# 0003 Problem codes

- Status: Decided, 2026-12-05
- Decider: the stage 1.01 plan review

## Context

Every problem has a stable code (Checking in `dev/design.md`). The design leaves the numbering of codes to the builder (Left to the builder). It fixes one number: FAM0031 is unhandled failure (Checking).

## Decision

- A code is `FAM` and four digits, as in `FAM0031`.
- Codes are numbered in order of arrival, from FAM0001. A number is never reused, even after its problem goes away.
- A number the design fixes belongs to its problem, and the count skips it. Today that is FAM0031.
- The codes live in one table, the `Code` enum in `src/problems.rs`. Its discriminant is the code's number, so the compiler holds that numbers are distinct. There is no second list: tests walk the enum. Review holds the order of arrival.
- Each code's title comes from one `match`. A title is a short lowercase phrase, such as `language line`. A name written in capitals, such as UTF-8, keeps them. A test checks that titles are distinct.

## Reason

Agents and CI steps match on codes, so a code must keep its meaning. Order of arrival needs no scheme to keep up: a new code takes the next free number. A number the design fixes is a promise in the spec. One table means a new code can't be missing from a second list.

## Cost if wrong

Hours before the first release. After it, every agent and CI step that matches on a code breaks.

## Source

- Checking, and Left to the builder, in `dev/design.md`
