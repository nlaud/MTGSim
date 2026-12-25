import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  life,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-combatants';
const COMBAT_DECK = 'Verify Mentor Deck';
const ARTIFACT_DECK = 'Verify Improvise Deck';
const DAY_DECK = 'Verify Daybound Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    COMBAT_DECK,
    [
      '10 Synthetic Drillmaster',
      '10 Synthetic Champion Skald',
      '10 Synthetic Cityfolk',
      '10 Synthetic Reveler',
      '10 Synthetic Assembler',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    ARTIFACT_DECK,
    [
      '15 Synthetic Gadgetry',
      '20 Synthetic Cog',
      '10 Synthetic Hauler',
      '15 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    DAY_DECK,
    [
      '15 Synthetic Shepherd',
      '10 Synthetic Nightfall',
      '10 Synthetic Dayfall',
      '15 Synthetic Forest',
    ].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

test('improvise pays with artifacts that are clicked on the table', async ({ page }) => {
  const { me } = await startScene(page, ARTIFACT_DECK, {
    hand: ['gadgetry'],
    battlefield: ['cog', 'cog', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Gadgetry');
  await expect(status(page)).toHaveText(/permanents to tap/);
  await pointerAway(page);
  await shot(page, FEATURE, 'improvise', 'Improvise: artifacts and lands can pay.');
  const cog = tile(page, 'viewer', 'Synthetic Cog').first();
  await hoverShot(page, FEATURE, 'improvise-hover', 'Hover on an artifact that can pay.', cog);
  await cog.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'improvise-tapped', 'The clicked artifact is tapped and paid {1}.');
  await autoPay(page);
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('31');
});

test('crew taps creatures that are clicked on the table', async ({ page }) => {
  await startScene(page, ARTIFACT_DECK, {
    battlefield: ['hauler'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  const hauler = tile(page, 'viewer', 'Synthetic Hauler');
  await hauler.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'crew-pick', 'Crew 3: the creatures are clicks on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'crew-pick-hover', 'Hover on a creature that can crew.', runt);
  await runt.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'crew-short', 'One creature of power 2 is not enough.');
  await tile(page, 'viewer', 'Verify Whelp').click();
  const crew = page.getByRole('button', { name: 'Crew', exact: true });
  await expect(crew).toBeEnabled();
  await hoverShot(page, FEATURE, 'crew-confirm-hover', 'Hover on the button that crews.', crew);
  await crew.click();
  await resolveWhatWasCast(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'crewed', 'The Vehicle is a creature, and both creatures are tapped.');
});

test('riot and fabricate ask as the creature enters', async ({ page }) => {
  await startScene(page, COMBAT_DECK, {
    hand: ['reveler', 'assembler'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Reveler');
  await autoPay(page);
  await passUntilRequest(page, 'chooseEffectOption');
  await pointerAway(page);
  await shot(page, FEATURE, 'riot', 'Riot: a +1/+1 counter or haste.');
  const haste = page.getByRole('dialog').getByRole('button', { name: /haste/i });
  await hoverShot(page, FEATURE, 'riot-hover', 'Hover on haste.', haste);
  await haste.click();
  await expect(tile(page, 'viewer', 'Synthetic Reveler')).toContainText('2/2');
  await clickHandCard(page, 'Synthetic Assembler');
  await autoPay(page);
  await passUntilRequest(page, 'chooseEffectOption');
  await pointerAway(page);
  await shot(page, FEATURE, 'fabricate', 'Fabricate 2: two counters or two Servos.');
  const servos = page.getByRole('dialog').getByRole('button', { name: /Servo/ });
  await hoverShot(page, FEATURE, 'fabricate-hover', 'Hover on the Servos.', servos);
  await servos.click();
  await expect(tile(page, 'viewer', 'Servo')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'fabricate-done', 'The Servo tokens on the table.');
});

test('mentor targets a smaller attacker, and boast waits for the attack', async ({ page }) => {
  const { me } = await startScene(page, COMBAT_DECK, {
    battlefield: ['drillmaster', 'skald', 'forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  const drillmaster = tile(page, 'viewer', 'Synthetic Drillmaster');
  const skald = tile(page, 'viewer', 'Synthetic Champion Skald');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.turnNumber === 3);
  await waitForRequest(page, 'declareAttackers');
  await drillmaster.click();
  await skald.click();
  await runt.click();
  await tile(page, 'viewer', 'Verify Whelp').click();
  await page.getByRole('button', { name: 'Attack (4)' }).click();
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'mentor-target', 'Mentor: the smaller attacker is a click.');
  await hoverShot(page, FEATURE, 'mentor-target-hover', 'Hover on the target.', runt);
  await runt.click();
  await resolveWhatWasCast(page);
  await expect(runt).toContainText('3/4');
  await expect(skald).toHaveClass(/can-activate/);
  await pointerAway(page);
  await shot(page, FEATURE, 'boast-ready', 'The creature that attacked can boast.');
  await skald.click();
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('34');
  await expect(skald).not.toHaveClass(/can-activate/);
});

test("the city's blessing at ten permanents, and the icons of the keywords", async ({ page }) => {
  const { me } = await startScene(page, COMBAT_DECK, { battlefield: ['cityfolk', 'drillmaster'] });
  await pointerAway(page);
  await shot(page, FEATURE, 'icons', 'The icons of ascend, afterlife, afflict and mentor.');
  await hoverShot(
    page,
    FEATURE,
    'icons-hover',
    'Hover on the creature with three of them.',
    tile(page, 'viewer', 'Synthetic Cityfolk'),
  );
  await sendDecision(
    page,
    {
      action: 'createTokens',
      seat: me,
      definition: {
        name: 'Verify Crowd',
        cardTypes: ['creature'],
        supertypes: [],
        subtypes: [],
        colors: [],
        power: 1,
        toughness: 1,
        keywords: [],
        abilities: [],
        manaCost: null,
        source: null,
      },
      qty: '9',
    },
    true,
  );
  await switchPov(page, me.toString());
  const header = page.locator(`#seat-${me.toString()} .who`);
  await expect(header).toContainText(/blessing/i);
  await pointerAway(page);
  await shot(page, FEATURE, 'blessing', "The seat has the city's blessing.");
  await hoverShot(page, FEATURE, 'blessing-hover', 'Hover on the seat header.', header, header);
});

test('daybound permanents turn over with day and night', async ({ page }) => {
  await startScene(page, DAY_DECK, {
    hand: ['shepherd', 'nightfall', 'dayfall'],
    battlefield: ['shepherd', 'forest'],
  });
  const shepherd = tile(page, 'viewer', 'Synthetic Shepherd');
  const ravager = tile(page, 'viewer', 'Synthetic Ravager');
  await expect(page.locator('.second-bar .day-night')).toContainText('Day');
  await pointerAway(page);
  await shot(page, FEATURE, 'daybound', 'A permanent with daybound makes it day.');
  await hoverShot(page, FEATURE, 'daybound-hover', 'Hover on the creature by day.', shepherd);
  await clickHandCard(page, 'Synthetic Nightfall');
  await clip(
    page,
    FEATURE,
    'nightfall',
    'The creature turns over as it becomes night.',
    async () => {
      await resolveWhatWasCast(page);
      await expect(ravager).toBeVisible();
    },
  );
  await pointerAway(page);
  await shot(page, FEATURE, 'nightbound', 'Its back face at night.');
  await hoverShot(page, FEATURE, 'nightbound-hover', 'Hover on the creature at night.', ravager);
  await clickHandCard(page, 'Synthetic Shepherd');
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(shepherd).toHaveCount(0);
  await pointerAway(page);
  await shot(page, FEATURE, 'enters-at-night', 'A second one entered with its back face up.');
});
