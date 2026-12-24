---
name: verify-mtgsim
description: Verify a change to MTGSim in the real web app and make the evidence for its pull request - screenshots of every new or changed UI state, the hover state of each control, GIFs of animations, and captioned videos of a mechanic played from start to finish. Covers every surface of the app: the game table at 2, 3 and 4 seats and in Commander, the hand and the cards cast from other zones, each kind of permanent (planeswalkers, battles, Auras, Equipment, Vehicles, Sagas, Classes, Rooms, dungeons), card faces, casting and mana, combat, dialogs, designations, the Sandbox, the New Game panel and the new run flow (deck tiles, the deck picker, More), the Decks screen (creating and editing decks), and the Replays screen (running simulations and reviewing their statistics and games). Use for every change before it is committed, and to update the pull request description. Also use to reproduce a UI bug end to end before fixing it.
---

# Verify MTGSim

This skill drives the real web app in a browser through user journeys, and captures evidence that a change works and looks right.
Every change needs it (see `AGENTS.md`).
The evidence goes in the pull request description: a screenshot of every new or changed UI state, the hover state of each control in it, and a GIF of anything that moves.
A new game mechanic also gets a video that plays it from start to finish.

The journeys are Playwright tests in `apps/web/verify/`.
They are not the e2e suite: they do not assert every rule, they show the change to a reviewer.
The feature map in [features/README.md](features/README.md) says how to reach each feature as a player and how to drive it.

## Launch

Run from `apps/web`.

```sh
FFMPEG=/path/to/ffmpeg pnpm verify                  # build the app, then run every journey
FFMPEG=/path/to/ffmpeg pnpm verify combat           # only the journeys in files that match
FFMPEG=/path/to/ffmpeg VERIFY_RUN=my-change pnpm verify   # name the evidence folder
FFMPEG=/path/to/ffmpeg pnpm verify:videos actions      # record the videos in files that match
```

`pnpm verify` builds the web app first, because the server serves the built files.
After a change to the web app, run `pnpm build` again before any run that skips `pnpm verify`.

The run starts its own servers and never touches a dev server or an e2e run.
Journey files run in parallel, one file at a time on each worker, and each worker has its own mtg-server (`apps/web/e2e/fixtures.ts`):

| Server        | Port                  | Data                                                                |
| ------------- | --------------------- | ------------------------------------------------------------------- |
| mtg-server    | 7800 + the worker (N) | `target/verify-servers/wN/` (`cache`, `data`, `runs`, `server.log`) |
| fake Scryfall | 7889                  | invented cards only                                                 |

`VERIFY_SERVER_PORT` and `VERIFY_FAKE_SCRYFALL_PORT` change the ports, and `E2E_WORKERS` changes the number of workers (half the cores, at most 6, by default).
Each server starts with the fake cards loaded.

The cards come from the fake Scryfall server (`crates/fake-scryfall`), so every card in the evidence is invented and safe to publish.
The browser shows its scroll bars, as a player sees them: Playwright hides them in headless Chromium by default, and the verify config turns that off.

To see a bug with real cards, put a journey in `apps/web/verify/real/` (that folder is gitignored) and run it with `VERIFY_REAL_CARDS=1`.
It uses the real card data in `.cache`, which every worker reads, and the ports from 7840.
That evidence goes to a folder that ends in `-local-real-cards`.
It shows cards that belong to Wizards of the Coast: look at it on this computer only, never commit it, never publish it, and never paste it into a pull request.

## Doctor

Check these when a run fails before the first journey starts:

- `ffmpeg -version` works, or `FFMPEG` names the program. Without it, a journey with a clip fails and leaves its frames in a temporary folder that the error names.
- Chromium for Playwright is installed: `pnpm --filter web exec playwright install chromium`.
- The ports 7800 up (one for each worker), 7840 up (real cards) and 7889 are free. A server left from an interrupted run holds its port: find it with `netstat -ano | grep :7800` and stop only a process that a verification run started.
- `cargo build --profile e2e -p mtg-server -p fake-scryfall --bins --examples` builds. The run does it first, and the first build takes minutes.
- For `VERIFY_REAL_CARDS=1`, `.cache/cards.sqlite` exists (`cargo xtask cards-update`).

## Drive

A journey is a Playwright test in `apps/web/verify/<feature>.spec.ts`.
Drive the app as a player does: click cards on the table, press Space to pass, hover controls.
Reuse the helpers of the e2e suite in `apps/web/e2e/table_helpers.ts` to set up a state fast:

- `seedDeck(request, name, text)` saves a deck of invented cards. `CARD` lists the invented cards by number.
- `startSandboxGame(page, decks, { needs })` starts a game and tries seeds until the opening hands hold the cards it needs. It leaves the page on the Sandbox view.
- `takeSeat(page, seat)` shows a seat and turns full control on, so the seat stops at every step.
- `sendDecision(page, { action: 'createTokens', ... }, true)` and `moveObjects` set up a board without playing it out.
- `passUntil(page, reached)` passes until a state, and goes to the seat that must answer. Its seat switching shows in a clip, so do not record it.
- `clickHandCard(page, name)` opens the hand and clicks a card.
- `syncCards(request)` downloads the card data again from the fake Scryfall. A worker's server already has it loaded, so a journey needs this call only after it changed the data.

A journey of the Decks or Replays screen starts from its address (`/decks`, `/replays`) and uses the forms as a player does.

The feature files say how to reach and drive each feature.
When a journey needs a card that the fake Scryfall does not have, add an invented card to `crates/fake-scryfall/src/table_ui_cards.rs` with a new number, and add the number to `CARD`.
Its text must not match the text of a real card.

## Evidence

Capture with the helpers in `apps/web/verify/evidence.ts`.
Each capture takes a caption that says what it proves, in the words of the pull request.

- `shot(page, feature, name, caption, part?)` is a screenshot of the page, or of one part of it with some room around it.
- `hoverShot(page, feature, name, caption, target, part?)` moves the real pointer over `target` and captures its hover state.
- `clip(page, feature, name, caption, action, tailMs?, part?)` records every frame the browser paints while `action` runs, and makes a GIF that plays at real speed.
  With `part`, the GIF shows only that part of the page, at its real size when it fits, so a small detail such as a scroll bar stays visible.

Capture every new or changed UI state:

- Each state as it first shows, with the pointer away (`page.mouse.move(5, 5)`), so nothing looks hovered.
- The hover state of each control in it.
- The focus state, when a key opens it (Space passes, so a dialog that opens on a pass opens after a key).
- A GIF of each animation, from the view of each seat it looks different from.
- The state at the window sizes it changes at. The table changes at 3 and 4 seats too.

The files go to `target/verify-evidence/<run>/<feature>/`, with a `manifest.json` that lists them with their captions.
`<run>` is `VERIFY_RUN`, or the time of the run.
Look at every capture before you publish it, and be picky: fix what looks off and run again.
To check a GIF frame by frame, tile its distinct frames into one picture:

```sh
ffmpeg -i clip.gif -vf "mpdecimate,scale=480:-1,tile=6x2" -frames:v 1 sheet.png
```

### Videos of a mechanic

A video shows a player use one mechanic from start to finish: the cards before, each click, the questions, and the result on the table.
Each step has a caption, and the pointer and its clicks are drawn on the picture.
The videos are in `apps/web/verify/videos/*.video.ts`, and only `pnpm verify:videos` records them.
Declare each one with `film(setup, play)` from `play.ts`:

```ts
film(
  {
    rule: '701.14',
    title: 'Fight',
    caption: 'Each creature deals damage equal to its power to the other.',
    me: { hand: ['brawl'], tokens: [token('Plain Ogre', 3, 3)] },
    opp: { tokens: [token('Small Goat', 1, 1)] },
  },
  async (t) => {
    await t.step('Cast a fight spell', () => t.cast('Brawl'));
    await t.step('Pick your 3/3', () => t.my('Plain Ogre').click());
    await t.step('Pick the 1/1 of Seat 2', () => t.their('Small Goat').click());
    await t.step('They fight: the Goat dies', () => t.resolve());
    await t.shows(t.their('Small Goat'), null);
  },
);
```

- `me` and `opp` say which cards are in each zone when the video starts. Name at most seven cards for one seat, because they all come from its opening hand.
- `before` plays up to the start of the video, and is not in it.
- `t.step(text, action)` shows the text, waits until a viewer can read it, and then does the action. Leave the action out to hold the result.
- `t.nextTurn` and `t.nextUpkeep` leave the turns between out of the video. `t.skip(action)` does the same for any other action.
- `t.lives`, `t.shows` and `expect` check that the game did what the captions say. Check the result in every video.
- A token can attack at once. A card moved to the battlefield is summoning sick.
- A keyword that triggers or has a value is an object in `token`, such as `{ kind: 'exalted' }` or `counted('bushido', 2)`. A plain string only shows its icon.

For a mechanic that `film` cannot set up, call `video(page, { rule, title, caption }, play)` from `video.ts` in any test.

A video is an animated AVIF file of 0.1 to 0.5 MB.
GitHub shows it in a description as an image that plays in a loop.
GitHub removes `<video>` tags, and shows a link to an MP4 file in a repository only as a link.

To look at a video, tile its frames. Stream 1 is the video, and stream 0 is a still picture:

```sh
ffmpeg -i video.avif -map 0:v:1 -vf "fps=1,scale=480:-1,tile=4x4" -frames:v 1 sheet.png
```

### Publish for a pull request

```sh
node verify/publish.ts <run> --pr <number> --dry-run   # print the Markdown, publish nothing
node verify/publish.ts <run> --pr <number>             # push the files and print the Markdown
node verify/publish.ts <run> --pr <number> --describe-videos   # also put the videos in the description
```

The helper commits the files to the orphan branch `verification-evidence` on origin, under `pr-<number>/<run>/`, without touching the working tree or the current branch.
It prints the Markdown for the pull request description, with links that name the commit, and saves it as `pr-evidence.md` in the run folder.
It refuses a `-local-real-cards` run.

Videos go to `pr-<number>/videos/`, one file for each mechanic, so a new recording replaces the old one.
`pr-<number>/videos/index.json` lists all of them, and `pr-videos.md` in the run folder has the Markdown for the whole list.
`--describe-videos` writes that Markdown in the description between `<!-- videos:start -->` and `<!-- videos:end -->`, and changes nothing outside these lines.
It adds the lines at the end when the description does not have them.
Each video takes about 185 of the 65,536 characters that GitHub allows in a description, so keep titles and captions short.

Put the other Markdown under a `### Screenshots` heading in the Verification section of the description.

## Cleanup

Each worker deletes its own folder in `target/verify-servers` when it starts.
No run deletes the screenshots and GIFs in `target/verify-evidence`, so the evidence of a run survives the next run.
Videos do not stay on the disk:

- `publish.ts` downloads each video from GitHub after the push. When the bytes are the same, it deletes the local file and its line in the manifest.
- The frames of a recording are in `target/verify-frames`, and are deleted when the video is made or fails.
- Each verification run and each publish first deletes what an interrupted run left: frames older than one hour, and videos older than 24 hours.

So publish the videos on the day you record them.
When the pull request has its evidence, delete the run folders you no longer need, and `target/verify-output` (the Playwright results of failed journeys).
Stop any server a run left behind (see Doctor), and only one a run started.

## Helpers

| File                                          | What it is                                                 |
| --------------------------------------------- | ---------------------------------------------------------- |
| `apps/web/playwright.verify.config.ts`        | The servers, ports, folders, and the real-card mode        |
| `apps/web/verify/evidence.ts`                 | `shot`, `hoverShot`, `clip`                                |
| `apps/web/verify/video.ts`                    | `video` records a mechanic in steps with captions          |
| `apps/web/verify/videos/play.ts`              | `film` sets up a table, and `Table` plays on it            |
| `apps/web/verify/videos/*.video.ts`           | The videos, one test for each mechanic                     |
| `apps/web/verify/files.ts`                    | The evidence folders, the manifest, and the cleanup        |
| `apps/web/verify/publish.ts`                  | Publishes a run and prints the Markdown                    |
| `apps/web/verify/*.spec.ts`                   | The journeys, one file for each feature                    |
| `apps/web/e2e/table_helpers.ts`               | Game setup and table helpers shared with the e2e suite     |
| `apps/web/e2e/hand.ts`                        | `openHand` and `clickHandCard`, as a player opens the hand |
| `apps/web/verify/scene.ts`                    | `startScene` starts a game with a board already in place   |
| `crates/fake-scryfall/src/commander_cards.rs` | The invented commanders                                    |
| `crates/fake-scryfall/src/table_ui_cards.rs`  | The invented cards                                         |
| `crates/fake-scryfall/src/video_cards.rs`     | The invented cards that only the videos use                |
| [features/](features/README.md)               | The feature map                                            |

## Keep this skill up to date

A change that adds or changes a UI state also adds or changes its journey and its feature file.
A change to how the app starts, its ports or its folders changes Launch, Doctor or Cleanup.
A new helper goes in Helpers.
