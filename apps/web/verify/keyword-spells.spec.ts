import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  passUntilRequest,
  resolveWhatWasCast,
  seatHeader,
  seedDeck,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-spells';
const COPIES_DECK = 'Verify Storm Deck';
const COSTS_DECK = 'Verify Offering Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    COPIES_DECK,
    [
      '12 Synthetic Squall',
      '12 Synthetic Chant',
      '12 Synthetic Scorch',
      '12 Synthetic Forest',
      '12 Synthetic Mountain',
    ].join('\n'),
  );
  await seedDeck(
    request,
    COSTS_DECK,
    [
      '10 Synthetic Braid',
      '10 Synthetic March',
      '10 Synthetic Reed Patron',
      '10 Synthetic Reed Kami',
      '10 Synthetic Forest',
      '10 Synthetic Mountain',
    ].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const costs = (page: Page) => page.getByRole('dialog', { name: /Additional costs/ });

test('splice adds the text of a card in hand, and storm copies show on the stack', async ({
  page,
}) => {
  const { opp } = await startScene(page, COPIES_DECK, {
    hand: ['chant', 'scorch', 'squall'],
    battlefield: ['forest', 'mountain', 'mountain'],
  });
  const seat = seatHeader(page, opp).first();
  await clickHandCard(page, 'Synthetic Chant');
  await waitForRequest(page, 'chooseHandCards');
  await openHand(page);
  const scorch = page.locator('.hand .hand-card.pickable[aria-label^="Synthetic Scorch"]').first();
  await expect(scorch).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'splice', 'Splice: the cards that can be spliced are outlined.');
  await hoverShot(page, FEATURE, 'splice-card-hover', 'Hover on a card to splice.', scorch);
  await scorch.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'splice-picked', 'One card is picked to be spliced.');
  const splice = page.getByRole('button', { name: /^Splice/ });
  await hoverShot(page, FEATURE, 'splice-confirm-hover', 'Hover on the Splice button.', splice);
  await splice.click();
  await waitForRequest(page, 'chooseTargets');
  await seat.click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Spliced: Synthetic Scorch/);
  await pointerAway(page);
  await shot(page, FEATURE, 'splice-stack', 'The spell on the stack names the spliced card.');
  await resolveWhatWasCast(page);
  await clickHandCard(page, 'Synthetic Squall');
  await waitForRequest(page, 'chooseTargets');
  await seat.click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'storm-trigger', 'Storm: its ability waits on the stack.');
  await passUntilRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'storm-copy',
    'The copy is on the stack above the spell and may get a new target.',
  );
});

test('entwine chooses every mode of the spell', async ({ page }) => {
  const { opp } = await startScene(page, COSTS_DECK, {
    hand: ['braid'],
    battlefield: ['forest', 'mountain'],
  });
  await clickHandCard(page, 'Synthetic Braid');
  await costs(page).waitFor();
  await pointerAway(page);
  await shot(page, FEATURE, 'entwine', 'Entwine is an additional cost of the spell.');
  const option = costs(page).getByRole('checkbox', { name: /Entwine/ });
  await hoverShot(page, FEATURE, 'entwine-hover', 'Hover on the entwine cost.', option);
  await option.click();
  await costs(page).getByRole('button', { name: 'Cast and pay' }).click();
  await waitForRequest(page, 'chooseTargets');
  await seatHeader(page, opp).first().click();
  await autoPay(page);
  await expect(page.locator('.stk-note').filter({ hasText: 'Entwined' })).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'entwine-stack', 'The entwined spell shows both modes.');
});

test('an offering sacrifices a permanent that is clicked on the table', async ({ page }) => {
  await startScene(page, COSTS_DECK, {
    hand: ['patron'],
    battlefield: ['forest', 'forest', 'kami'],
  });
  await clickHandCard(page, 'Synthetic Reed Patron');
  await costs(page).waitFor();
  await pointerAway(page);
  await shot(page, FEATURE, 'offering-cost', 'Offering is the only way to pay for the spell.');
  await costs(page).getByRole('button', { name: 'Cast and pay' }).click();
  await expect(status(page)).toHaveText(/Offering/);
  const kami = tile(page, 'viewer', 'Synthetic Reed Kami');
  await pointerAway(page);
  await shot(page, FEATURE, 'offering', 'The permanent to sacrifice is a click on the table.');
  await hoverShot(page, FEATURE, 'offering-hover', 'Hover on the permanent to offer.', kami);
  await kami.click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Offering/);
  await expect(kami).toHaveCount(0);
  await pointerAway(page);
  await shot(page, FEATURE, 'offering-stack', 'The permanent is gone and the spell is cast.');
});

test('creatures pay for convoke with a click', async ({ page }) => {
  await startScene(page, COSTS_DECK, {
    hand: ['march', 'mountain'],
    battlefield: ['forest', 'kami'],
    creatures: ['Verify Goat', 'Verify Ogre'],
  });
  await clickHandCard(page, 'Synthetic March');
  await expect(status(page)).toHaveText(/permanents to tap/);
  const goat = tile(page, 'viewer', 'Verify Goat');
  await pointerAway(page);
  await shot(page, FEATURE, 'convoke', 'Convoke: the creatures that can pay are outlined.');
  await hoverShot(page, FEATURE, 'convoke-hover', 'Hover on a creature that can pay.', goat);
  await goat.click();
  await expect(page.getByLabel('Cost left to pay')).toHaveText('{1}{G}');
  await pointerAway(page);
  await shot(page, FEATURE, 'convoke-tapped', 'One creature is tapped and the cost is lower.');
  await tile(page, 'viewer', 'Synthetic Reed Kami').click();
  await tile(page, 'viewer', 'Verify Ogre').click();
  await expect(page.locator('.stack-panel .stk')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'convoke-cast', 'Three creatures paid for the spell.');
});
