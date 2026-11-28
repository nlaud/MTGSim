# MTGSim TODO

The plan behind these tasks is in [docs/plan.md](docs/plan.md).

## Table UI

- [ ] Cards moving between zones glide from the old place to the new one, for every zone change.

## Simulator

- [ ] The search bot beats the heuristic bot by a clear margin in mirror matches.
- [ ] Priority steps stay cheap: compute castable and blocked cards in one pass.
- [ ] A mandatory loop where a token copies the spell that made it ends the game in a draw (rule 104.4b).

## Phase 6 - Commander and multiplayer

- [ ] `Format` config: starting life, deck size, copy limit, sideboard, player count, mulligan and variant options.
- [ ] Free-for-All with attack multiple players (rules 802, 806).
- [ ] Players leaving the game and object cleanup (rule 800.4a).
- [ ] Commander: command zone, commander designation, tax, zone-change choice and commander damage (rules 903.3, 903.6-903.10).
- [ ] Commander deck validation: 100 cards, singleton and color identity (rules 903.4, 903.5).
- [ ] Partner, Background, companion and other commander variants.
- [ ] UI: 3 and 4 seat table layout, commander damage tracker, command zone.

Verify in the UI: play a four-seat Commander game from one browser, switching point of view each priority pass.

## Phase 7 - Coverage growth and new releases

- [ ] Work the coverage report from the most common unparsed phrase downward.
- [ ] Add a release checklist: refresh bulk data, diff the rules text, report coverage for the new set, add missing registry entries.
- [ ] Turn Scryfall rulings into scenario tests for cards with tricky interactions.
- [ ] Fuzz the engine with random bots and assert invariants after every decision.
- [ ] Differential checks against known results for well-documented interactions.
- [ ] Keep an explicit list of card families that will stay unimplemented, with the reason shown on the flag.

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
