# Bot protocol

A bot plays one seat of a game by reading JSON messages and writing JSON messages.
The protocol has no language of its own.
The same messages go over two transports: stdio, where `mtg-sim` runs your program, and WebSocket, where a server runs the game and your program connects to it.
The browser UI speaks the same messages.

The types live in `crates/mtg-core/src/protocol.rs`, and the Rust tests write their TypeScript form to `apps/web/src/generated`.

## Messages

Every message is one JSON object with a `type` field.
Keys are camelCase.

### Host to bot

`hello` is the first message on every connection.

```json
{ "type": "hello", "protocolVersion": 1, "seat": 0, "playerCount": 2 }
```

`seat` is the seat the bot plays, or `null` for a viewer with full information.

`seatView` shows the game from one seat.
`decisionRequest` is set when this seat has to decide, and `null` otherwise.
Hidden cards (the other seats' hands, the libraries) are not in the view.

```json
{"type":"seatView","view":{"viewerSeat":0,"turnNumber":1,"activePlayer":0,"phase":"beginning","step":"upkeep","players":[...],"battlefield":[],"stack":[],"decisionIndex":14,"log":[]},
 "decisionRequest":{"kind":"priority","seat":0,"actions":[{"kind":"playLand","groupId":3}],"blocked":[]}}
```

`gameOver` comes once, after the last view.
`placements` has one entry per seat: 1 is a winner, and seats that share a place share a number.

```json
{ "type": "gameOver", "placements": [1, 2], "reason": "..." }
```

`error` says the last message of the bot was refused.
The game stays where it was, and the bot may send another decision.

```json
{ "type": "error", "message": "Invalid decision: ..." }
```

### Bot to host

`decision` answers the pending request of the bot's seat.

```json
{ "type": "decision", "decision": { "action": "playLand", "groupId": 3 } }
```

`answers` is optional: it is the `decisionIndex` of the view the decision was made on.
When a decision that answered a request came after that view, the request is gone, and the host drops the decision without an error.
Sandbox commands, loop recording and concessions in between do not answer a request, so the decision still counts.
This keeps a second answer to the same request, sent before the next view came, from being refused or from answering the next request.
A decision without `answers` answers whatever request is pending.

```json
{ "type": "decision", "decision": { "action": "passPriority" }, "answers": 14 }
```

A decision is a tagged object, `action` names the kind.
The kind has to fit the request: `mulligan` is answered with `keep` or `mulligan`, `priority` with `passPriority`, `playLand`, `castSpell` or `activateAbility`, and so on.
See `decisionRequest` and `decision` in `apps/web/src/generated` for every shape.

## Multiplayer and Commander

A game has 2 seats or more, as many as its format allows: up to 6 for the constructed formats, Commander and Brawl, and up to 8 for Freeform.
`hello` has `playerCount`, and `gameOver` has one placement for every seat.
A seat that has left the game (it lost or conceded) never gets a decision request again, and its objects are gone from the views (rule 800.4a).

Three decisions and one request belong to these games:

- `concede` gives up the game of a seat (rule 104.3a).
  It is legal at any time, also when another seat has priority: `{ "action": "concede", "seat": 2 }`.
  The seat that is conceding does not have to be the seat that has a pending request.
- `takeCompanion` is a priority action of the kind `takeCompanion` with a `groupId`.
  Answer it with `{ "action": "takeCompanion", "groupId": 41 }` to pay {3} and put the companion into your hand (rule 116.2g).
- `chooseCommandZone` is a request with `seat`, `object`, `commander` and `zone`.
  It asks whether a commander goes to the command zone instead of the zone it is in or would go to (rules 903.9a and 903.9b).
  Answer with `{ "action": "chooseCommandZone", "moveIt": true }` or `false`.
  The engine always asks, because the choice is part of the replay.

A commander in the command zone is cast with the normal `castSpell` priority action, and the cost of that action includes the tax of earlier casts (rule 903.8).
`seatView` has `commanders` (for each commander: its owner, how often it was cast, its tax and the combat damage each player took from it) and `outsideGame` (the companion zone).

## Example exchange

A game of two seats, from the bot's side (seat 0).
Lines starting with `<` come from the host, lines starting with `>` come from the bot.
Views are cut to `...`.

```text
< {"type":"hello","protocolVersion":1,"seat":0,"playerCount":2}
< {"type":"seatView","view":{...},"decisionRequest":{"kind":"mulligan","seat":0,"mulliganCount":0}}
> {"type":"decision","decision":{"action":"keep"}}
< {"type":"seatView","view":{...},"decisionRequest":{"kind":"priority","seat":0,"actions":[{"kind":"playLand","groupId":3}],"blocked":[]}}
> {"type":"decision","decision":{"action":"playLand","groupId":3}}
< {"type":"seatView","view":{...},"decisionRequest":{"kind":"priority","seat":0,"actions":[],"blocked":[]}}
> {"type":"decision","decision":{"action":"passPriority"}}
...
< {"type":"seatView","view":{...},"decisionRequest":{"kind":"gameOver","winner":0,"reason":"..."}}
< {"type":"gameOver","placements":[1,2],"reason":"..."}
```

## stdio transport

`mtg-sim` starts the program as a child process.
It writes one JSON message a line to the program's standard input and reads one JSON message a line from its standard output.
Standard error goes to the terminal, so use it for logs.

- `mtg-sim` sends `hello` first, then one `seatView` for every decision of the seat.
  Views for other seats are not sent.
- The bot answers each `seatView` that has a `decisionRequest` with exactly one `decision` line, and flushes its output.
- When the game is over, standard input closes.
  The bot should exit then.
- A crash, a timeout (60 seconds a decision) or a line that is not a valid decision counts as a refused decision.
  The engine plays a legal decision for that seat instead and counts it in `refusedDecisions` of the game record.
  After a bad line the bot is stopped, and every later decision of its seat is played by the engine.
- A decision that edits the table (`createTokens`, `moveObjects`, `setLife` and the recording commands) is never accepted from a bot.

Bots appear as `stdio:<command>` in the results.
The command runs through the system shell (`sh -c`, or `cmd /C` on Windows).

`crates/mtg-py/examples/stdio_bot.py` is a small complete bot.
The hidden command `mtg-sim stdio-bot --bot <random|heuristic>` plays the same protocol with a simple policy that only reads the request, and the Rust tests use it to test the transport.

## WebSocket transport

The server (`mtg-server`) runs the games.
Create a game, with a built-in bot on some seats and `null` on the seats that you play yourself:

```text
POST /api/games
{"deckSlugs":["my-deck","my-deck"],"seed":7,"bots":[null,"heuristic"]}
-> {"gameId":"..."}
```

`bots` has one entry per seat.
The built-in bots are `random`, `heuristic` and `search`.
The server plays those seats itself, and it refuses decisions that come over a socket for them.

Then connect one socket for your seat:

```text
ws://127.0.0.1:7878/api/games/<gameId>/ws?view=0
```

`view` is a seat number, or `full` for a viewer that sees everything and may use the sandbox commands.
The server sends `hello`, then a `seatView` after every change, and `gameOver` at the end.
Send `{"type":"decision",...}` text frames to answer.
A decision that is not allowed gets an `error` message.

A game with 3 or more seats works the same way: give `deckSlugs` and `bots` one entry per seat.

`format` is optional: `commander`, `brawl`, `standard`, `freeform` and so on.
It sets the starting life, the commander rules and the seat range (`GET /api/formats` lists them).
Without `format`, the game takes the format that all the decks were saved for.
If the decks were saved for different formats, the game uses Freeform rules, and the answer has a `note` that says so.
A `format` that differs from the format of a deck is refused with an error that names the decks.
A Commander or Brawl deck brings its commanders and its companion from the `Commander` and `Companion` sections of the decklist.

## Python

`mtgsim.MtgEnv` runs the same game in process, without a server, and its observations and actions are these JSON shapes as dicts.
Give `format="commander"` and `players=4` for a Commander game with the commanders of the decks.
See the "Bots" section of `README.md`.
