# MTGSim TODO

The plan behind these tasks is in [docs/plan.md](docs/plan.md).

## Table UI

- [ ] Cards moving between zones glide from the old place to the new one, for every zone change.
- [ ] Each player's exile pile shows on the table and opens like the graveyard.
- [ ] The mana pool shows which mana has a spending limit.
- [ ] Table layout for 5 and 6 seats, so the new game form can offer every seat count a format allows.

## Simulator

- [ ] The search bot beats the heuristic bot by a clear margin in mirror matches.
- [ ] Priority steps stay cheap: compute castable and blocked cards in one pass.
- [ ] A mandatory loop where a token copies the spell that made it ends the game in a draw (rule 104.4b).

## Phase 7 - Coverage growth and new releases

- [ ] Wave 2 (keywords): K1 (701 actions), K2 (702.1-702.98 abilities), K3 (702.99+ abilities).
- [ ] The rooms of the Undercity and of the three regular dungeons that do nothing yet get their effects (Wave 2).
- [ ] Searching a library, looking at the top cards of a library and choosing among them, with table UI (Wave 2).
- [ ] The rooms of the dungeon whose card text names no exits get the exits that its card shows.
- [ ] Wave 3 (card coverage): C1 (triggers/conditions), C2 (one-shot effects), C3 (statics/costs/replacements), C4 (object phrases/layouts).
- [ ] Wave 4 (hardening): H1 (fuzz and invariants), H2 (differential tests and ruling scenarios), H3 (release check and docs).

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
