import type { Page } from '@playwright/test';
import type { KeywordId } from '../src/generated/KeywordId';
import type { KeywordAbility } from '../src/generated/KeywordAbility';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  creature,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seatHeader,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-counters';
const DECK = 'Verify Graft Deck';
const AURA_DECK = 'Verify Aura Swap Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '12 Synthetic Sprout',
      '12 Synthetic Mayfly',
      '12 Synthetic Mimic',
      '12 Synthetic Forest',
      '12 Synthetic Mountain',
    ].join('\n'),
  );
  await seedDeck(
    request,
    AURA_DECK,
    [
      '12 Synthetic Mantle',
      '12 Synthetic Cloak',
      '12 Synthetic Palisade',
      '24 Synthetic Mountain',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const counted = (kind: KeywordId, value: string): KeywordAbility => ({
  kind,
  cost: [],
  quality: null,
  value: { fixed: value },
});

test('graft moves a counter to the creature that enters', async ({ page }) => {
  await startScene(page, DECK, {
    hand: ['sprout', 'mimic'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Sprout');
  await autoPay(page);
  await resolveWhatWasCast(page);
  const sprout = tile(page, 'viewer', 'Synthetic Sprout');
  await expect(sprout).toContainText('2/2');
  await clickHandCard(page, 'Synthetic Mimic');
  await autoPay(page);
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'graft', 'Graft: a counter may move to the creature that entered.');
  const yes = page.getByRole('button', { name: /^Yes/ });
  await hoverShot(page, FEATURE, 'graft-hover', 'Hover on the choice to move it.', yes);
  await yes.click();
  await expect(tile(page, 'viewer', 'Synthetic Mimic')).toContainText('2/2');
  await pointerAway(page);
  await shot(page, FEATURE, 'graft-done', 'The counter moved, and changeling has an icon.');
});

test('vanishing shows its time counters on the tile', async ({ page }) => {
  await startScene(page, DECK, { hand: ['mayfly'], battlefield: ['forest'] });
  await clickHandCard(page, 'Synthetic Mayfly');
  await autoPay(page);
  await resolveWhatWasCast(page);
  const mayfly = tile(page, 'viewer', 'Synthetic Mayfly');
  await expect(mayfly.locator('.badge-time')).toContainText('3');
  await pointerAway(page);
  await shot(page, FEATURE, 'vanishing', 'Vanishing: the time counters are a badge on the tile.');
});

test('poisonous gives poison counters that show at the player', async ({ page }) => {
  const { me, opp } = await startScene(page, DECK, {});
  await sendDecision(
    page,
    {
      action: 'createTokens',
      seat: me,
      definition: {
        ...creature('Verify Viper', 2),
        abilities: [
          { keywordWith: counted('poisonous', '2') },
          { keywordWith: counted('frenzy', '1') },
          { keywordWith: counted('absorb', '1') },
        ],
      },
      qty: '1',
    },
    true,
  );
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await pointerAway(page);
  await shot(page, FEATURE, 'poisonous-icons', 'Poisonous, frenzy and absorb have an icon.');
  await tile(page, 'viewer', 'Verify Viper').click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await switchPov(page, me.toString());
  await expect(seatHeader(page, opp).first()).toContainText('2');
  await pointerAway(page);
  await shot(page, FEATURE, 'poisonous', 'The poison counters show at the player.');
});

test('aura swap picks an Aura of the hand', async ({ page }) => {
  await startScene(page, AURA_DECK, {
    hand: ['mantle', 'cloak'],
    battlefield: ['mountain', 'mountain'],
    creatures: ['Verify Host'],
  });
  await clickHandCard(page, 'Synthetic Mantle');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Verify Host').click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await page.locator('.bf-attach', { hasText: 'Synthetic Mantle' }).first().click();
  await autoPay(page);
  await passUntilRequest(page, 'chooseHandCards');
  await openHand(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'aura-swap', 'Aura swap: an Aura card of the hand can be picked.');
  const cloak = page.locator('.hand .hand-card.pickable[aria-label^="Synthetic Cloak"]').first();
  await hoverShot(page, FEATURE, 'aura-swap-hover', 'Hover on the Aura card.', cloak);
  await cloak.click();
  const swap = page.getByRole('button', { name: /^Swap/ });
  await hoverShot(page, FEATURE, 'aura-swap-confirm', 'Hover on the Swap button.', swap);
  await swap.click();
  await expect(tile(page, 'viewer', 'Verify Host')).toContainText('7/6');
  await pointerAway(page);
  await shot(page, FEATURE, 'aura-swap-done', 'The other Aura is on the creature now.');
});

test('fortify attaches to a land that is clicked on the table', async ({ page }) => {
  await startScene(page, AURA_DECK, { battlefield: ['mountain', 'mountain', 'palisade'] });
  await tile(page, 'viewer', 'Synthetic Palisade').click();
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'fortify', 'Fortify: the land is a click on the table.');
  const land = tile(page, 'viewer', 'Synthetic Mountain');
  await hoverShot(page, FEATURE, 'fortify-hover', 'Hover on the land to fortify.', land);
  await land.click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(page.locator('.bf-attach', { hasText: 'Synthetic Palisade' })).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'fortify-done', 'The Fortification is attached to the land.');
});
