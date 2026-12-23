# Agent instructions for MTGSim

These rules are for every agent that works in this repository.
`CLAUDE.md` imports this file, so edit only this file: the two always say the same.

## Verify every change

Every change is verified in the real web app with the `verify-mtgsim` skill (`.claude/skills/verify-mtgsim/SKILL.md`) before it is committed.

- Run the journeys of every feature the change touches, and look at every capture.
- A bug fix starts with a journey that shows the bug, as a player meets it. The same journey then shows the fix.
- Fix what looks off in the captures, also when the change did not cause it.

## Evidence in the pull request

The pull request description shows the evidence, published with `node verify/publish.ts <run> --pr <number>`:

- A screenshot of every UI state that the change adds or changes.
- The hover state of every control in those states.
- A GIF of everything that moves: animations, such as the attack charge, and transitions.
- A video of each new game mechanic, used from start to finish.
- The states at the window sizes and seat counts where they look different.

A change with no UI change says so in the Verification section, with the journeys or tests that prove it.
When a journey cannot run, the description says which one and why.

## Keep the skill up to date

A change that adds or changes a UI state adds or changes its journey in `apps/web/verify/` and its feature file in `.claude/skills/verify-mtgsim/features/`.
A change to how the app starts, its ports, its folders or the evidence helpers changes `SKILL.md` in the same pull request.

## Content that belongs to Wizards of the Coast

Never commit card text, card images, rules text, or cached card data, and never publish them in a pull request.
The verification evidence uses the invented cards of the fake Scryfall server.
Evidence made with real cards (`VERIFY_REAL_CARDS=1`) stays on the computer that made it.
Run `git add -A` and then `cargo xtask content-check` before each commit.
