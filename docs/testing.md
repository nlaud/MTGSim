# Rules Test Framework (v2)

This document describes the rules test framework, file structure, syntax, test statuses, and execution commands.

## Overview

The rules test framework in `crates/mtg-scenario` validates engine behavior against Magic rules.
All test files use the `.rules` extension and reside in `tests/rules/<three-digit-section>/`.
Each file tests one or more rules using synthetic cards with invented wording.

## Content Policy

Strict content rules apply to all test files and documentation:

- Never copy any sentence from the Comprehensive Rules into a tracked file.
- Never copy Oracle text, ruling text, or real card names into a tracked file.
- Always use invented cards with invented names and invented text.
- Refer to rules strictly by number (for example: rule 702.19).

## File Organization

Files are organized by three-digit rule sections:

```
tests/rules/
  100/
    100.1-general.rules
  500/
    509.1-declare-blockers.rules
  702/
    702.19-trample.rules
```

File naming convention:
`<rule-number>-<slug>.rules`, where the rule number is the first `rule` line of the file and the folder is its three-digit section.

## File Structure

A `.rules` file has three main parts:

1. Header directives (`rule`, `title`).
2. Shared card definitions (`card`, `multiface`).
3. One or more test blocks (`test "<name>"` with indented steps).

### Headers

- `rule <number>`: Identifies a rule number tested by this file. Name the most specific subrule that a test checks, such as `601.2h` and not `601`. Multiple `rule` lines can be declared if tests cover multiple subrules.
- `title <description>`: A short summary of what the file covers, written in plain language.

### Shared Card Definitions

Cards defined at file level are shared by every test in the file:

```
card "Test Bear" {1}{G} Creature - Bear 2/2:
card "Test Bolt" {R} Instant: Deals 3 damage to any target.
card "Test Growth" {G} Instant: Target synthetic creature gains +3/+3 until the end of turn.
```

### Tests and Steps

Each test starts with `test "<name>"` at the start of a line.
Indented lines below the test header specify steps.
Steps use BDD-style keywords:

- `given`: Setup initial board state, life totals, mana pools, or game phases.
- `when`: Execute actions, cast spells, activate abilities, or declare attackers/blockers.
- `then`: Assert conditions on zones, permanents, life totals, or decision state.
- `and`: Continue the preceding step type (`given`, `when`, or `then`).

### Step Syntax Examples

#### Given (Setup)

- `given seat 1 life: 20`
- `given seat 1 speed: 4`
- `given seat 1 mana G: 2`
- `given seat 1 battlefield: Test Bear`
- `given seat 1 hand: Test Bolt`
- `given seat 2 battlefield: Test Wall`
- `given turn 3 declare attackers, seat 1`
- `given next random results: heads, 6, tails` (fixes the next coin flips and die rolls, in order; a coin flip takes the next `heads` or `tails`, a die roll takes the next face number)
- `given seat 1 battlefield: "Test Vora, the Bold" x1, Test Bear x2`
  A name that holds a comma goes in double quotes, because a comma separates the items of a zone.
- `interchangeable "Test Alpha" "Test Beta"` (as a line of its own, before the tests)
  Makes the two cards have interchangeable names (rule 201.3): the legend rule and same-name filters treat them as one name.
- `given seat 1 circledwb: Test Spires x1`
  The colors circled for a card while the deck was built (rule 207.5), here white and blue.

#### When (Actions and Decisions)

Every `when` step names who acts, so a seat that is not the one that decides now fails the step.

- `when seat 1 casts Test Bolt targeting seat 2`
- `when seat 1 casts Test Bear without paying`
- `when seat 1 casts Test Rite targeting seat 2 "Test Bear" and seat 1 "Test Cub"`
- `when seat 1 casts Test Weak Drain sacrificing "Test Thrull"`
- `when seat 1 casts Test Recall modes 0,1 targeting seat 1 "Test Bear"`
- `when seat 1 casts Test Fireball x 3`
- `when seat 1 pays automatically`
- `when seat 1 pays by hand`
- `when seat 1 cancels the cast`
- `when seat 1 plays the land Test Forest`
- `when seat 1 activates Test Rod` (its first activated ability)
- `when seat 1 activates Test Sage loyalty -2 targeting seat 2`
- `when seat 1 activates Test Rig ability 1`
- `when seat 1 activates Test Mine x2 choosing colors black:1 green:1`
- `when seat 1 passes priority`
- `when all pass`
- `when the game reaches turn 3 upkeep` (everyone passes, and nobody attacks or blocks, until that step of that turn)
- `when seat 1 attacks with Test Bear against seat 2`
- `when seat 1 attacks with Test Bear x2 against seat 2 and Test Ogre against seat 3`
- `when seat 1 attacks with Test Bander x2 and Test Bear and Test Ogre banding 1+2` (the first and the second part of the attack are one band; `banding 1+2, 3+4` makes two, and `banding 1` makes a band of the copies of one part)
- `when seat 2 blocks Test Bear with Test Wall`
- `when seat 1 declares no attackers`
- `when seat 2 declares no blockers`
- `when seat 2 blocks Test Ogre with Test Squire x4 each 2 and Test Brute with Test Knight joining block 1`
- `when seat 1 divides damage "Test Ogre": "Test Wall" 1*3 1*0`
- `when seat 1 targets seat 2 "Test Bear" and seat 1`
- `when seat 1 orders triggers 0, 1`
- `when seat 1 accepts the optional effect`
- `when seat 1 declines the optional effect`
- `when seat 1 pays the cost` (of a ward ability or of an effect that says "unless" or "you may pay")
- `when seat 1 declines to pay the cost`
- `when seat 1 chooses the color black`
- `when seat 1 chooses the colors red:1 green:1`
- `when seat 1 turns Test Morpher face up` (for the first cost that the seat can pay)
- `when seat 1 turns Test Morpher face up for {3}{G}`
- `when seat 1 suspends Test Bolt` (the special action of a card with suspend in the hand)
- `when seat 1 plots Test Bolt` and `then seat 1 cannot plot Test Bolt` (the special action of a card with plot in the hand)
- `when seat 1 exiles graveyard Test Bear x2, Test Elf` (collects evidence, forages)
- `when seat 1 waterbends with Test Bear x2, Test Rock` (or `with nothing`)
- `when seat 1 teams up with Test Bear x2, Test Elf` (the creatures tapped for a teamwork cost)
- `when seat 1 chooses option 0` (villainous choice, endure, forage, discover, optional additional cost)
- `when seat 1 time travels +Test Clock, -Test Hour`
- `when seat 1 copies seat 1 "Test Bear"`
- `when seat 1 declines to copy`
- `when seat 1 beholds Test Dragon` (a card in the hand or a permanent on the battlefield)
- `when seat 1 declines to behold` (pays the extra mana of a behold-or-pay cost instead)
- `when seat 1 proliferates seat 1 "Test Bear" and seat 2` (or `proliferates nothing`)
- `when seat 1 chooses permanent seat 1 "Test Bear"` (the first pile of that name)
- `when seat 1 chooses the player seat 2`
- `when seat 1 votes 0` (the first choice of the vote)
- `when seat 1 votes no more` (declines an additional vote)
- `when seat 1 exerts Test Runner x2 and Test Bear` (as they attack)
- `when seat 1 exerts nothing`
- `when seat 1 keeps legend 2`
- `when seat 1 enchants seat 1 "Test Bear"`
- `when seat 1 discards Test Card, Test Zap`
- `when seat 3 concedes`
- `when seat 1 takes the companion`
- `when a bot answers` (answers the pending question with a legal decision, as a simple bot does)
- `when the recording starts`
- `when the recording stops`
- `when the recording repeats 1000000 times`

A name with a number, such as `Test Bear #2`, is the second pile of that name on the battlefield.

In `blocks`, the attacker comes first and the blocker second.
`each K` says that the blockers block one attacker per K of them, and `joining block N` says that a block takes the attackers of block N of the same declaration.

#### Then (Assertions)

- `then seat 2 life is 17`
- `then seat 1 has 3 black mana`
- `then seat 1 has 1 pile of Test Swamp`
- `then seat 1 has 2 piles of Test Restorer`
- `then seat 2 graveyard has Test Wall`
- `then seat 1 phased-out has Test Bear x2` (the permanents that phased out under the control of seat 1)
- `then seat 2 suspended has Test Relic x1` (the suspended cards seat 2 owns, as the view of seat 2 lists them)
- `then the top card of seat 1 graveyard is Test Bear` (also `library`)
- `then seat 1 battlefield is empty`
- `then Test Bear is tapped`
- `then Test Bear is untapped`
- `then Test Blade is attached to Test Bear`
- `then Test Curse is attached to seat 2`
- `then Test Blade is not attached`
- `then Test Bear is 5/5`
- `then seat 1 graveyard card "Test Bear" has 1 stickers` (also `exile`)
- `then seat 1 Test Bear is summoning sick`
- `then Test Bear has 1 +1/+1 counters`
- `then Test Wall has 3 damage`
- `then the stack has Test Bolt`
- `then the stack is empty`
- `then seat 1 can cast Test Growth`
- `then seat 1 cannot cast Test Bolt`
- `when seat 1 pays life for a symbol of green`
- `then seat 1 cannot pay life for a symbol of green`
- `then the most X seat 1 can pay is 2` (while seat 1 chooses X for a spell or an ability)
- `then seat 1 cannot turn Test Morpher face up`
- `then seat 1 cannot suspend Test Bolt`
- `then seat 2 cannot block with Test Wall` (while seat 2 declares blockers; give the seat another creature that can block, or the game never asks)
- `then seat 1 is asked to <kind>`
- `then seat 2 has lost`
- `then the game is a draw`
- `then the game is over and seat 2 won`
- `then seat 1 commander deck is legal`
- `then Test Bear is green`
- `then every effect did what its text says`
- `then the legal targets for target 1 are seat 1, seat 2 "Test Bear"`
- `then the question from "Test Zap" says: <rules text of the spell>`
- `then the stack entry from "Rad counters" says: <what the ability on the stack says>`
- `then an ability of "Test Bear" says: <the text of one of its activated abilities>`
- `then the question cannot be cancelled`
- `then seat 2 log says: Seat 1 casts Test Bolt`
- `then seat 2 log never says: Test Morpher`
- `then seat 1 is refused attacking with Test Rig against seat 2`
- `then seat 2 is refused blocking Test Bear with Test Wall`
- `then seat 1 is refused declaring no attackers`
- `then seat 2 is refused declaring no blockers`
- `then seat 1 is refused dividing damage "Test Ogre": "Test Wall" 1*3`
- `then seat 1 is refused targeting seat 2 "Test Bear"`
- `then seat 1 is refused choosing library cards Test Plains` (while seat 1 searches a library)
- `then seat 1 is refused beholding Test Goblin`
- `then seat 1 is refused choosing permanent seat 1 "Test Bear"`
- `then seat 1 is refused exiling graveyard Test Bear`
- `then seat 1 is refused time traveling +Test Clock, -Test Clock`
- `then seat 2 is shown library cards Test Artifact, Test Artifact` (every card the search shows, in any order)

An `and` step keeps the kind of the step before it.
The older terse forms (`expect seat 1 mana black: 0`, `cast "Test Bolt"`, `activate seat 1 "Test Rod"`, `cancel cast`, `auto pay` and the like) still parse for compatibility, but they are deprecated and no `.rules` file uses them.

### Pending Tests

When an engine feature is not yet implemented, a test can be marked with `pending "<reason>"`:

```
test "unimplemented mechanic test"
    pending "engine does not yet support mechanic X"
    given seat 1 battlefield: Test Mechanic Card
    when seat 1 attacks with Test Mechanic Card
    then seat 2 life is 18
```

Rules for pending tests:

- A pending test executes during suite runs.
- If the test fails, the suite passes (acknowledged pending gap).
- If the test passes, the suite FAILS with an Unexpected Pass error. This forces removal of the `pending` marker once the engine supports the mechanic.

## Adding a Test for a Rule

1. Check `tests/rules/<section>/` for an existing `.rules` file covering the rule number.
2. If a file exists, add a new `test "<name>"` block.
3. If no file exists, create a new file named `<rule-number>-<slug>.rules`.
4. Include `rule <number>` and `title <short title>` headers.
5. Define any synthetic cards needed for the test using `card` lines.
6. Write test steps with `given`, `when`, `then`, and `and`.
7. Run the test locally with `cargo xtask rules-test <rule-number>`.

## Commands

### Run all rules tests

```sh
cargo nextest run -p mtg-scenario --test it rules_suite
```

Or via xtask:

```sh
cargo xtask rules-test
```

### Run tests filtered by rule prefix

To run tests for a specific rule or chapter:

```sh
cargo xtask rules-test 702.19
cargo xtask rules-test 5
```

### Run the tests of another folder

To try tests out before they go into `tests/rules`, put them in a folder of their own:

```sh
cargo xtask rules-test --dir target/tmp/rules
```

### Output and Error Reporting

When a test assertion fails, the runner displays:

- The file path and test name.
- The failed step and source line number.
- The error message.
- A side-by-side comparison of expected and actual zone contents or permanent states.
- The complete board state at the point of failure.
