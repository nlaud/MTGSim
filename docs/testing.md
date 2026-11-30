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
`<rule-number>-<slug>.rules`

## File Structure

A `.rules` file has three main parts:

1. Header directives (`rule`, `title`).
2. Shared card definitions (`card`, `multiface`).
3. One or more test blocks (`test "<name>"` with indented steps).

### Headers

- `rule <number>`: Identifies a rule number tested by this file. Multiple `rule` lines can be declared if tests cover multiple related subrules.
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
- `given seat 1 mana G: 2`
- `given seat 1 battlefield: Test Bear`
- `given seat 1 hand: Test Bolt`
- `given seat 2 battlefield: Test Wall`
- `given turn 3 declare attackers, seat 1`

#### When (Actions and Decisions)

- `when seat 1 casts Test Bolt targeting seat 2`
- `when seat 1 casts unpaid Test Bear`
- `when seat 1 attacks with Test Bear`
- `when seat 2 blocks Test Bear with Test Wall`
- `when seat 1 activates "Test Rod"`
- `when all pass`

#### Then (Assertions)

- `then seat 2 life is 17`
- `then seat 2 graveyard has Test Wall`
- `then seat 1 battlefield is empty`
- `then Test Bear is tapped`
- `then Test Bear is untapped`
- `then Test Bear is 5/5`
- `then Test Bear has 1 +1/+1 counters`
- `then Test Wall has 3 damage`
- `then the stack has Test Bolt`
- `then the stack is empty`
- `then seat 1 can cast Test Growth`
- `then seat 1 cannot cast Test Bolt`
- `then seat 2 cannot block with Test Wall`
- `then seat 1 is asked to <kind>`
- `then seat 2 has lost`
- `then the game is a draw`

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
cargo test -p mtg-scenario --test rules_suite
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

### Output and Error Reporting

When a test assertion fails, the runner displays:

- The file path and test name.
- The failed step and source line number.
- The error message.
- A side-by-side comparison of expected and actual zone contents or permanent states.
- The complete board state at the point of failure.
