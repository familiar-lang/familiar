@AGENTS.md

## Claude Code

- `.claude/settings.json` denies, in both shell tools, pushing to `main`, a bare `--force`, `--no-verify` and a raw `gh pr merge`. `--force-with-lease` on your own branch is allowed.
- A hook in `.claude/settings.json` runs `.claude/hooks/format.sh` after each edit.
- Start Claude Code in the repo's root. Started from a folder above it, `.claude/settings.json` doesn't load, so neither its deny rules nor its hook apply.
- Read `dev/design.md` by section: Grep for the heading, then Read with an offset and a limit.
- Write a stage's plan as `dev/workflow.md` says, not with the superpowers writing-plans skill, which writes task steps. Build its issues with the subagent-driven-development skill. Where that skill differs from `dev/workflow.md`, the workflow wins.
- Run the simplify pass as `dev/workflow.md` says, not with `/simplify`, which makes its own changes.
