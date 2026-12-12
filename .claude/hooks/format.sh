#!/usr/bin/env bash
# Claude Code runs this after each edit: it formats the package and the fuzz
# crate when a Rust file has changed. A pass is silent. A failure prints
# rustfmt's error and exits 2, which shows the error to the agent.
# Never use it in place of the gate: it formats, and checks nothing else.
set -euo pipefail

cd "$(dirname "$0")/../.."

[ -n "$(git status --porcelain -- '*.rs')" ] || exit 0
{ cargo fmt --all && cargo fmt --manifest-path fuzz/Cargo.toml; } >&2 || exit 2
