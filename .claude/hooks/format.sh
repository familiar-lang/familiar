#!/usr/bin/env bash
# Claude Code runs this after each edit: it formats the package and the fuzz
# crate when any Rust file differs from the last commit. A pass is silent. A
# failure prints rustfmt's error or git's and exits 2, which shows it to the
# agent.
# Never use it in place of the gate: it formats, and checks nothing else.
set -euo pipefail

cd "$(dirname "$0")/../.."

changed=$(git status --porcelain -- '*.rs') || exit 2
[ -n "$changed" ] || exit 0
{ cargo fmt --all && cargo fmt --manifest-path fuzz/Cargo.toml; } >&2 || exit 2
