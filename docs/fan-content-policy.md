# Fan Content Policy Notes

This document summarizes the Wizards of the Coast Fan Content Policy as it applies to MTGSim.
The official policy is published at https://company.wizards.com/en/legal/fancontentpolicy.
The policy page states that it was last updated on November 15, 2017.
This summary was verified against the policy page on 2026-11-16.

## Current Project Status

MTGSim is currently a private development project.
Nothing in the Fan Content Policy blocks private development work.

## Requirements Before Any Public Release

A public release must comply with every requirement of the Fan Content Policy.
The project must be free of charge for every user.
The project must not require payment, registration, or any form of paywall.
Donations, advertising, and sponsorships are permitted only when they do not gate or restrict access.
The project must display the unofficial Fan Content notice specified in section 2 of the policy, including the Wizards copyright line, in the user interface and in the README.
The exact wording of that notice must be copied directly from the policy page at release time.
The project must not display Wizards logos or trademarks.
The policy FAQ explicitly names the mana symbols image among the prohibited trademarks.
Notices on Wizards material must remain intact.
No third-party intellectual property may be used without permission from its owner.
All content must remain appropriate.
Wizards may demand removal of Fan Content at any time, and MTGSim must comply immediately.

## Assessment of the Two Unclear Points

The policy text leaves two points unclear for a rules simulator.
The project owner assessed both points on 2026-11-16 and decided that neither one blocks a public release.
This is a project decision and not legal advice.

### Wizards Material in Other Games

The policy forbids the use of Wizards material in other games.
MTGSim is not another game.
It simulates Magic itself and adds no game of its own.
The project reads the clause as a rule against Wizards material in a different game, such as a custom card game.

### Game Mechanics

The policy FAQ states that game mechanics need written permission.
Copyright protects the expression of a game, such as rules text, card text, card names and art.
Copyright does not protect the mechanics or the logic of a game.
The patent on the trading card game method expired in 2014.
The engine implements the rules as logic, refers to rules by number and contains no code for a specific card.
Thus the engine does not depend on a license from Wizards.

### Limits of This Assessment

Card text and card images are Wizards material, also when the app gets them from Scryfall at run time.
A public build that shows them depends on the Fan Content Policy and on the Scryfall terms, so every requirement above still applies.
The FAQ statement about game mechanics is the position of Wizards on what the policy covers.
If Wizards decides that MTGSim is outside the policy, the permission to show card text and card images goes away, even though the engine itself needs no permission.
The name of the game and its symbols are trademarks.
The project uses the name only to say what it simulates, and it uses no logos.
Wizards can ask for removal at any time and for any reason, so this assessment is not a promise that Wizards will not object.
A paid or paywalled version changes this assessment.

## Repository Compliance

This repository currently contains no material owned by Wizards of the Coast.
No rules text, card text, card images, or Scryfall datasets are committed.
The continuous integration content check enforces this requirement on every pull request and push.
