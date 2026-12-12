#!/usr/bin/env bash
# Claude Code runs this when an agent ends its turn: clippy with warnings as
# errors, when a Rust file or a lint setting has changed. A pass is silent. A
# failure prints clippy's findings and exits 2, so the agent goes on to fix
# them. A second stop in a row is let through, and the gate catches the rest.
# Never use it in place of the gate: it skips the tests and the text checks.
set -euo pipefail

cd "$(dirname "$0")/../.."

grep -Eq '"stop_hook_active" *: *true' && exit 0
[ -n "$(git status --porcelain -- '*.rs' Cargo.toml clippy.toml)" ] || exit 0
cargo clippy --locked --all-targets --message-format short -- -D warnings >&2 || exit 2
