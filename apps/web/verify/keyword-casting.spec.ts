import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  life,
  passOnce,
  resolveStack,
  seedDeck,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-casting';
const CYCLING_DECK = 'Verify Cycling Deck';
const KICKER_DECK = 'Verify Kicker Deck';
const MADNESS_DECK = 'Verify Madness Deck';

test.describe.configure({ timeout: 120_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, CYCLING_DECK, '20 Synthetic Drifter\n40 Synthetic Forest');
  await seedDeck(
    request,
    KICKER_DECK,
    [
      '10 Synthetic Legate',
      '10 Synthetic Swarm',
      '10 Synthetic Refrain',
      '10 Synthetic Feast',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    MADNESS_DECK,
    '20 Synthetic Frenzy\n20 Synthetic Fling\n20 Synthetic Forest',
  );
});

const costs = (page: Page) => page.getByRole('dialog', { name: /Additional costs/ });
const stackEntry = (page: Page, name: string) =>
  page.locator('.stack-panel .stk', { hasText: name });

async function autoPay(page: Page) {
  await page.getByRole('button', { name: 'Auto pay' }).click();
}

test('cycling is an ability of the card in hand', async ({ page }) => {
  const { me } = await startScene(page, CYCLING_DECK, {
    hand: ['drifter'],
    battlefield: ['forest'],
  });
  await openHand(page);
  await clickHandCard(page, 'Synthetic Drifter');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Cycling');
  await pointerAway(page);
  await shot(page, FEATURE, 'cycling-dialog', 'A card with cycling offers its ability.', dialog);
  const cycle = dialog.getByRole('button', { name: /Cycling/ });
  await hoverShot(page, FEATURE, 'cycling-hover', 'The hover state of cycling.', cycle, dialog);
  await cycle.click();
  await autoPay(page);
  await expect(page.locator('.stack-panel .stk')).toHaveCount(2);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'cycling-on-stack',
    'Cycling and the trigger of the cycled card are on the stack.',
  );
  await resolveStack(page);
  await expect.poll(() => life(page, me)).toBe('21');
});

test('a spell with two kicker costs asks which ones to pay', async ({ page }) => {
  await startScene(page, KICKER_DECK, {
    hand: ['legate', 'legate'],
    battlefield: ['forest', 'forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Legate');
  const dialog = costs(page);
  await expect(dialog.getByRole('checkbox')).toHaveCount(2);
  await pointerAway(page);
  await shot(page, FEATURE, 'kicker-none', 'Two kicker costs, none chosen.', dialog);
  await dialog.getByRole('checkbox').first().click();
  await dialog.getByRole('checkbox').nth(1).click();
  await expect(dialog.getByRole('status')).toContainText('{3}{G}');
  await pointerAway(page);
  await shot(page, FEATURE, 'kicker-both', 'Both kicker costs are chosen.', dialog);
  await hoverShot(
    page,
    FEATURE,
    'kicker-hover',
    'The hover state of a kicker cost.',
    dialog.getByRole('checkbox').first(),
    dialog,
  );
  const cast = dialog.getByRole('button', { name: 'Cast and pay' });
  await hoverShot(page, FEATURE, 'kicker-cast-hover', 'The hover state of Cast.', cast, dialog);
  await cast.click();
  await autoPay(page);
  await expect(stackEntry(page, 'Synthetic Legate').locator('.stk-note')).toHaveText([
    'Kicked 2 times',
  ]);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'kicked-on-stack',
    'The kicked spell on the stack says how often it was kicked.',
    page.locator('.stack-panel'),
  );
});

test('kicker costs that cannot be paid together leave one choice', async ({ page }) => {
  await startScene(page, KICKER_DECK, {
    hand: ['legate'],
    battlefield: ['forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Legate');
  const boxes = costs(page).getByRole('checkbox');
  await boxes.first().click();
  await boxes.nth(1).click();
  await expect(boxes.first()).toHaveAttribute('aria-checked', 'false');
  await expect(boxes.nth(1)).toHaveAttribute('aria-checked', 'true');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'kicker-one-only',
    'With mana for one kicker cost, a second choice replaces the first.',
    costs(page),
  );
});

test('multikicker counts how often it is paid', async ({ page }) => {
  await startScene(page, KICKER_DECK, {
    hand: ['swarm'],
    battlefield: ['forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Swarm');
  const dialog = costs(page);
  const more = dialog.getByRole('button', { name: 'More for Multikicker' });
  await more.click();
  await more.click();
  await expect(more).toBeDisabled();
  await pointerAway(page);
  await shot(page, FEATURE, 'multikicker', 'Multikicker is paid twice.', dialog);
  await hoverShot(
    page,
    FEATURE,
    'multikicker-hover',
    'The hover state of the stepper.',
    dialog.getByRole('button', { name: 'Less for Multikicker' }),
    dialog,
  );
  await dialog.getByRole('button', { name: 'Cast and pay' }).click();
  await autoPay(page);
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Swarm')).toContainText('3/3');
});

test('buyback returns the card to hand', async ({ page }) => {
  const { me } = await startScene(page, KICKER_DECK, {
    hand: ['refrain'],
    battlefield: ['forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Refrain');
  const dialog = costs(page);
  await dialog.getByRole('checkbox', { name: /Buyback/ }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'buyback', 'Buyback says what it does.', dialog);
  await dialog.getByRole('button', { name: 'Cast and pay' }).click();
  await autoPay(page);
  await expect(stackEntry(page, 'Synthetic Refrain').locator('.stk-note')).toHaveText(['Buyback']);
  await passOnce(page);
  await expect.poll(() => life(page, me)).toBe('21');
  await openHand(page);
  await expect(
    page.locator('.hand .hand-card[aria-label^="Synthetic Refrain"]').first(),
  ).toBeVisible();
});

test('a kicker cost can be a sacrifice', async ({ page }) => {
  await startScene(page, KICKER_DECK, {
    hand: ['feast'],
    battlefield: ['forest'],
    creatures: ['Synthetic Offering', 'Verify Ogre'],
  });
  await clickHandCard(page, 'Synthetic Feast');
  const dialog = costs(page);
  await dialog.getByRole('checkbox', { name: /Sacrifice a creature/ }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'kicker-sacrifice', 'A kicker cost that is a sacrifice.', dialog);
  await dialog.getByRole('button', { name: 'Cast and pay' }).click();
  await tile(page, 'viewer', 'Synthetic Offering').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'kicker-sacrifice-pick', 'The creature is picked on the table.');
});

test('madness offers the discarded card', async ({ page }) => {
  const { me } = await startScene(page, MADNESS_DECK, {
    hand: ['fling', 'frenzy'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Fling');
  await passOnce(page);
  await waitForRequest(page, 'discardToHandSize');
  await switchPov(page, me.toString());
  await openHand(page);
  await page.locator('.hand .hand-card[aria-label^="Synthetic Frenzy"]').first().click();
  await page.getByRole('button', { name: 'Confirm', exact: true }).click();
  await expect(stackEntry(page, 'Synthetic Frenzy')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'madness-trigger',
    'The discarded card is in exile and its madness trigger is on the stack.',
  );
  await passOnce(page);
  await switchPov(page, me.toString());
  const offer = page.getByRole('dialog', { name: /Synthetic Frenzy/ });
  await expect(offer).toContainText('madness cost');
  await pointerAway(page);
  await shot(page, FEATURE, 'madness-offer', 'The owner may cast it for its madness cost.', offer);
  await hoverShot(
    page,
    FEATURE,
    'madness-offer-hover',
    'The hover state of the answer.',
    offer.getByRole('button', { name: 'Yes' }),
    offer,
  );
  await offer.getByRole('button', { name: 'Yes' }).click();
  await autoPay(page);
  await expect(stackEntry(page, 'Synthetic Frenzy').locator('.stk-note')).toHaveText(['Madness']);
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Frenzy')).toBeVisible();
});
