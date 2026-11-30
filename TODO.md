# MTGSim TODO

The plan behind these tasks is in [docs/plan.md](docs/plan.md).

## Table UI

- [ ] Cards moving between zones glide from the old place to the new one, for every zone change.
- [ ] Table layout for 5 and 6 seats, so the new game form can offer every seat count a format allows.

## Simulator

- [ ] The search bot beats the heuristic bot by a clear margin in mirror matches.
- [ ] Priority steps stay cheap: compute castable and blocked cards in one pass.
- [ ] A mandatory loop where a token copies the spell that made it ends the game in a draw (rule 104.4b).

## Phase 7 - Coverage growth and new releases

- [ ] Work the coverage report from the most common unparsed phrase downward.
- [ ] Add a release checklist: refresh bulk data, diff the rules text, report coverage for the new set, add missing registry entries.
- [ ] Turn Scryfall rulings into scenario tests for cards with tricky interactions.
- [ ] Fuzz the engine with random bots and assert invariants after every decision.
- [ ] Differential checks against known results for well-documented interactions.
- [ ] Keep an explicit list of card families that will stay unimplemented, with the reason shown on the flag.
- [ ] An unsupported card keeps the card types of its type line, so an unsupported land can still be played.

Verify in the UI: the number of flagged cards in real decks goes down release by release, and each remaining flag says why.

## Phase 8 - Online multiplayer

- [ ] Lobbies, seat assignment and reconnection.
- [ ] Spectators and replays shared by link.
- [ ] Timers and shortcut proposals between real players (rule 733.2).
- [ ] Accounts and server deployment.
- [ ] Show the unofficial Fan Content notice in the UI and in the README, as `docs/fan-content-policy.md` describes.
- [ ] Optional desktop packaging with Tauri around the same web UI.

Verify in the UI: two browsers on two machines play the same game with correct hidden information.

## Cross-cutting

- [ ] Rules scenario tests named by rule number.
- [ ] End-to-end browser tests for every UI flow, including screenshots.
- [ ] Keyboard control for every decision.
- [ ] Zero warnings policy for clippy, lint and tests, and no flaky tests.
