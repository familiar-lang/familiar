@AGENTS.md

## Claude Code

- Start Claude Code in the repo's root. Started from a folder above it, `.claude/settings.json` doesn't load, so neither its deny rules nor its hook apply. The hook formats each Rust file after an edit.
- Read `dev/design.md` by section: Grep for the heading, then Read with an offset and a limit.
- Where a skill differs from the docs in `dev/`, the docs win. Run the simplify pass as `dev/workflow.md` says, not with `/simplify`, which makes its own changes.
