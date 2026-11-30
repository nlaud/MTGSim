# MTGSim plan

A Magic: The Gathering simulator with one Rust rules engine and two front ends.
The first front end is a web table where one person drives every seat and switches point of view.
The second front end is a fast headless simulator that bots call to test decks against each other.
The task list for the coming phases is in [TODO.md](../TODO.md).
The detailed Phase 7 program is in [docs/phase-7.md](phase-7.md).

A visual version of this plan, with a mock of the table, lives in `.lavish/project-plan.html`.
That page is local only and is not committed.
The rules reference is downloaded locally into `docs/rules/` and is not committed either.
See `docs/rules/README.md` for how to fetch it.

## Guiding principles

- One engine, many consumers.
  The UI, the bots, the network layer and the replay system all talk to the engine through the same decision protocol.
- Everything is counted.
  Permanents, stack objects, events, triggers, counters, mana and life all carry an exact quantity, so a billion identical tokens cost the same as one.
- Card behavior comes from Oracle text.
  The engine interprets a typed ability IR, and a parser compiles Oracle text into that IR.
  No card has hand-written Rust.
- New mechanics are additions, not rewrites.
  A new keyword is a registry entry, a new effect is one new IR node plus its interpreter, and a new format is one config value.
- The UI grows with the engine.
  Every phase ends with something that can be clicked through and checked by eye.
- Deterministic by construction.
  A seed plus the list of decisions reproduces any game exactly.
- Nothing owned by Wizards of the Coast goes into git.
  See the content policy below.

## Content policy

Rules text, card text, card images and anything cached from Scryfall are owned by Wizards of the Coast.
None of it is ever committed.
Code, tests and docs refer to rules by number only, never by quoted text.
Tests and fixtures use invented cards with invented wording.

## Architecture

```
crates/
  mtg-ir        Typed ability IR: abilities, effects, selectors, values, costs, durations
  mtg-core      Game state, counted groups, zones, decision protocol, rules engine (no IO)
  mtg-text      Oracle text tokenizer, grammar, AST, lowering to IR
  mtg-cards     Scryfall client and cache, card database, decklists, format legality
  mtg-scenario  Rules scenario scripts: set up a board, apply decisions, assert the result
  mtg-sim       Headless runner, Bot trait, built-in bots, statistics, replay files, CLI
  mtg-server    HTTP and WebSocket session host, per-seat views, image proxy cache
  mtg-replay    Compact replay files: one game (.mtgr) and all games of a run (.mtgpack)
  mtg-py        Python bindings for bots
apps/web        TypeScript UI, types generated from the Rust protocol
docs/rules      Local copy of the Comprehensive Rules (ignored by git)
tests/          Rules scenario scripts and golden replays
```

## Decisions (confirmed in review on 2026-11-16)

- App shell: web UI served by a local Rust server over WebSocket.
  The server is authoritative and sends each seat only what that seat may see.
  Hotseat play is one browser holding every seat, and online play later is the same seats on different connections.
- Frontend stack: React, TypeScript, Vite and Motion for shared-layout card movement.
- Number type: exact unbounded integers with an inline 64-bit fast path that promotes to a big integer on overflow.
- Unsupported cards: the simulator refuses decks that contain them, and the table loads them as inert cards with a visible warning.
- First card pool: a curated set of simple starter decks, then coverage-driven growth.
- Bot API order: Rust trait first, then Python bindings, then a language-neutral JSON protocol.
- Animations always run (decided on 2026-11-16).
  They ignore the reduced-motion setting of the operating system and the browser, so no code checks `prefers-reduced-motion`.

## Risks

- Oracle text coverage is the long pole.
  Mitigation: coverage report, parser fallthrough diagnostics, visible support flags and a shrinking override file.
- Batch resolution can change outcomes if applied where single steps would differ.
  Mitigation: batch only effects proven order-independent, fall back to single steps, and fuzz batch against single-step results.
- The layer system and replacement effects are easy to get subtly wrong.
  Mitigation: scenario tests built from the rules examples and Scryfall rulings.
- Pinning can explode group counts when a huge group is targeted member by member.
  Mitigation: counted references, where one counted stack group refers to a counted set of members.
- Scryfall terms and rate limits may change.
  Mitigation: bulk files as the main source, strict caching and one client module.
- Wizards-owned material could slip into git through a fixture, a snapshot or a cache file.
  Mitigation: the content policy, `.gitignore` and the CI content check, which also compares tracked files with the local card data.

## References

- Scryfall API documentation: https://scryfall.com/docs/api
- Scryfall bulk data listing: https://api.scryfall.com/bulk-data
- Magic rules page: https://magic.wizards.com/en/rules
- Wizards Fan Content Policy: https://company.wizards.com/en/legal/fancontentpolicy
- Rules text source: https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt
