#!/usr/bin/env bash
# Verifies the tree: bash scripts/gate.sh
#
# Runs, in order: the format check of the package and of the fuzz crate,
# the check that both lock files agree on the crates `fam` is built from,
# clippy with warnings as errors, clippy again on the library built with
# `--cfg fuzzing`, clippy for each supported target but the host, the tests,
# a search for the em dash and for markers of unfinished work in every file git
# tracks or doesn't ignore, and the length limits on AGENTS.md and CLAUDE.md. A
# pass prints "gate: green, <n> tests". A failure prints "gate: <check>" and
# exits 1, and so does a test run where no test passed.
# Never skip or weaken a check to get green, and never report green from a run
# you didn't see.
set -euo pipefail

fail() { echo "gate: $*" >&2; exit 1; }

cd "$(dirname "$0")/.."

cargo fmt --all --check || fail "format"
cargo fmt --manifest-path fuzz/Cargo.toml --check || fail "format"
built_from() { cargo tree --locked "$@" -p fam -e no-dev --target all --prefix none --no-dedupe | sort -u; }
# Not read inside the diff: a `cargo tree` that fails in `<(...)` stops nothing,
# and two empty lists are equal.
root=$(built_from) || fail "cargo tree fails on Cargo.lock"
fuzz=$(built_from --manifest-path fuzz/Cargo.toml) ||
    fail 'cargo tree fails on fuzz/Cargo.lock. "What a change brings with it" in dev/testing.md says how to mend it.'
diff -U0 --label Cargo.lock --label fuzz/Cargo.lock <(echo "$root") <(echo "$fuzz") ||
    fail 'the lock files differ on a crate `fam` is built from. "What a change brings with it" in dev/testing.md says how to mend it.'
cargo clippy --locked --all-targets -- -D warnings || fail "clippy"
# Flags after `--` reach only `fam`, so the dependencies aren't rebuilt for `cfg(fuzzing)`.
cargo clippy --locked --lib -- --cfg fuzzing -D warnings || fail "clippy"
# A build for one system never compiles the code for the other, so each target
# in rust-toolchain.toml that isn't this host is checked too.
host=$(rustc -vV | sed -n 's/^host: //p')
targets=$(sed -n 's/^targets = \[\(.*\)\]$/\1/p' rust-toolchain.toml | tr -d '",')
[ -n "$targets" ] || fail "no targets in rust-toolchain.toml"
for target in $targets; do
    [ "$target" = "$host" ] ||
        cargo clippy --locked --all-targets --target "$target" -- -D warnings || fail "clippy for $target"
done

# The copy for the count goes to a file. tee /dev/stderr would reopen stderr and truncate it when it is a file.
log=$(mktemp)
trap 'rm -f "$log"' EXIT
cargo test --locked | tee "$log" || fail "tests"
passed=$(awk '/^test result:/ { n += $4 } END { print n + 0 }' "$log")
[ "$passed" -gt 0 ] || fail "no tests ran"

em_dash=$'\xe2\x80\x94'
# git grep exits 1 when nothing matches, and above 1 when the search itself fails.
search=0
git grep -I -n --untracked -F "$em_dash" || search=$?
case $search in
    0) fail "em dash" ;;
    1) ;;
    *) fail "em dash search" ;;
esac

# This file names the markers, so it is the one file not searched.
search=0
git grep -I -n --untracked -w -E 'TODO|FIXME|HACK|XXX' -- ':!scripts/gate.sh' || search=$?
case $search in
    0) fail "a marker of unfinished work. Finish it, or open an issue and delete the marker." ;;
    1) ;;
    *) fail "marker search" ;;
esac

# awk counts a last line with no final LF, which wc -l misses.
[ "$(awk 'END { print NR }' AGENTS.md)" -le 100 ] || fail "AGENTS.md is over 100 lines"
[ "$(awk 'END { print NR }' CLAUDE.md)" -le 15 ] || fail "CLAUDE.md is over 15 lines"

echo "gate: green, $passed tests"
