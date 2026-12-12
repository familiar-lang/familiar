@AGENTS.md

## Claude Code

- `.claude/settings.json` denies, in both shell tools, pushing to `main`, a bare `--force`, `--no-verify` and a raw `gh pr merge`. `--force-with-lease` on your own branch is allowed.
- Hooks in `.claude/settings.json` run `.claude/hooks/format.sh` after each edit and `.claude/hooks/lint.sh` when an agent ends its turn. When the lint hook hands back findings, fix them before stopping.
- Read `dev/design.md` by section: Grep for the heading, then Read with an offset and a limit.
- Write task plans with the superpowers writing-plans skill, and build them with its subagent-driven-development skill. Where a skill differs from `dev/workflow.md`, the workflow wins.
- Run the simplify pass as `dev/workflow.md` says, not with `/simplify`, which makes its own changes.
