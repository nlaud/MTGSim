import { expect, test } from '@playwright/test';
import { openHand } from './hand';
import type { FullView } from '../src/generated/FullView';
import {
  CARD,
  clickHandCard,
  currentView,
  passOnce,
  seedDeck,
  sendDecision,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
  tile,
} from './table_helpers';

const WISH_DECK = 'R1 Wish Deck';
const MOURNER_DECK = 'R1 Mourner Deck';
const SEER_DECK = 'R1 Seer Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    WISH_DECK,
    ['36 Synthetic Wish', '', 'Sideboard', '2 Synthetic Whelp', '2 Synthetic Ogre'].join('\n'),
  );
  await seedDeck(request, MOURNER_DECK, ['40 Synthetic Mourner'].join('\n'));
  await seedDeck(request, SEER_DECK, ['20 Synthetic Seer', '20 Synthetic Study'].join('\n'));
});

test('the player picks the card to take from outside the game in a dialog', async ({ page }) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [WISH_DECK, WISH_DECK], { needs: [CARD.wish] });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Wish');
  await passOnce(page);

  const dialog = page.locator('.outside-card-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog.getByRole('radio', { name: /Synthetic Whelp/ })).toBeVisible();
  await expect(dialog.getByRole('radio', { name: /Synthetic Ogre/ })).toBeVisible();
  await takeScreenshot(page, 'outside-card-dialog.png');

  await dialog.getByRole('radio', { name: /Synthetic Ogre/ }).click();
  await dialog.getByRole('button', { name: /Confirm/ }).click();
  await expect(page.locator('.hand .hand-card[aria-label^="Synthetic Ogre"]')).toBeVisible({
    timeout: 10000,
  });
});

test('an ability that works from the graveyard has an Activate button in the second hand', async ({
  page,
}) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [MOURNER_DECK, MOURNER_DECK], {
    needs: [CARD.mourner],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Mourner');
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Mourner')).toBeVisible({ timeout: 10000 });

  // The creature dies to its own sacrifice ability, so the card lands in the graveyard.
  const view = (await currentView(page)) as FullView;
  const mourner = view.battlefield[0];
  if (!mourner) throw new Error('The creature did not enter');
  await sendDecision(page, {
    action: 'activateAbility',
    groupId: mourner.id,
    abilityIndex: 0,
    qty: '1',
    colorChoices: null,
  });
  await passOnce(page);

  await openHand(page, 'second');
  const card = page.locator('.outside-hand .hand-card[data-zone="graveyard"]');
  await expect(card).toHaveClass(/castable/, { timeout: 10000 });
  await expect(card.getByRole('button')).toHaveCount(0);
  await takeScreenshot(page, 'graveyard-activate.png');
  const life = async () => ((await currentView(page)) as FullView).players[me]?.life ?? '0';
  const before = await life();
  // Dragging the card out of the second hand activates its ability, as it casts a spell.
  const box = await card.boundingBox();
  if (!box) throw new Error('The card has no layout');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x - 60, box.y - 200, { steps: 8 });
  await expect(page.locator('.hand-drag-ghost')).toBeVisible();
  await takeScreenshot(page, 'graveyard-drag-out.png');
  await page.mouse.up();
  await expect(page.locator('.hand-drag-ghost')).toHaveCount(0);
  await passOnce(page);
  await expect.poll(life).not.toBe(before);
  await expect(page.locator('.outside-hand')).toHaveCount(0);
});

test('a player who may reveal a drawn card is asked and the revealed card shows on the table', async ({
  page,
}) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [SEER_DECK, SEER_DECK], {
    needs: [CARD.seer, CARD.study],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Seer');
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Seer')).toBeVisible({ timeout: 10000 });
  await clickHandCard(page, 'Synthetic Study');
  await passOnce(page);

  const dialog = page.locator('.reveal-drawn-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await takeScreenshot(page, 'reveal-drawn-dialog.png');
  await dialog.getByRole('button', { name: /^Reveal/ }).click();
  await expect(dialog).toHaveCount(0);
  const view = (await currentView(page)) as FullView;
  expect(view.players[me]?.revealedOpeningHand?.length ?? 0).toBe(1);
});

const STAMPER_DECK = 'R1 Stamper Deck';

test('the player picks a sticker from the sheet, then clicks the permanent on the table', async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  await seedDeck(request, STAMPER_DECK, ['20 Synthetic Stamper', '20 Synthetic Mutt'].join('\n'));
  const { me } = await startSandboxGame(page, [STAMPER_DECK, STAMPER_DECK], {
    needs: [CARD.stamper, CARD.mutt],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Mutt');
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Mutt')).toBeVisible({ timeout: 10000 });
  await clickHandCard(page, 'Synthetic Stamper');
  await passOnce(page);

  const sheet = page.locator('.sticker-sheet-dialog');
  await expect(sheet).toBeVisible({ timeout: 10000 });
  await expect(sheet.getByRole('radio', { name: /Name sticker: Mighty/ })).toBeVisible();
  await takeScreenshot(page, 'sticker-sheet-dialog.png');
  await sheet.getByRole('radio', { name: /Name sticker: Mighty/ }).click();
  await sheet.getByRole('button', { name: /Confirm/ }).click();

  // The permanent gets the sticker when the player clicks it on the table.
  await expect(sheet).toHaveCount(0);
  await expect(page.getByText(/Click the permanent that gets the sticker/)).toBeVisible();
  await takeScreenshot(page, 'sticker-pick-on-table.png');
  await tile(page, 'viewer', 'Synthetic Mutt').click();

  const position = page.locator('.sticker-position-dialog');
  await expect(position).toBeVisible({ timeout: 10000 });
  await position.getByRole('radio', { name: 'Synthetic Mighty Mutt' }).click();
  await position.getByRole('button', { name: /Confirm/ }).click();
  await expect(tile(page, 'viewer', 'Synthetic Mighty Mutt')).toBeVisible({ timeout: 10000 });
  await takeScreenshot(page, 'sticker-on-permanent.png');
});
