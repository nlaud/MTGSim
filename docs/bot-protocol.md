# Bot protocol

A bot plays one seat of a game by reading JSON messages and writing JSON messages.
The protocol has no language of its own.
The same messages go over two transports: stdio, where `mtg-sim` runs your program, and WebSocket, where a server runs the game and your program connects to it.
The browser UI speaks the same messages.

The types live in `crates/mtg-core/src/protocol.rs`, and `cargo test` writes their TypeScript form to `apps/web/src/generated`.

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

A decision is a tagged object, `action` names the kind.
The kind has to fit the request: `mulligan` is answered with `keep` or `mulligan`, `priority` with `passPriority`, `playLand`, `castSpell` or `activateAbility`, and so on.
See `decisionRequest` and `decision` in `apps/web/src/generated` for every shape.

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

A game with 3 or 4 seats works the same way: give `deckSlugs` and `bots` one entry per seat.

## Python

`mtgsim.MtgEnv` runs the same game in process, without a server, and its observations and actions are these JSON shapes as dicts.
See the "Bots" section of `README.md`.
