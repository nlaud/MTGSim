import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  clickHandCard,
  currentView,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const MUTATE_DECK = 'M6 Mutate Deck';
const ORDER_DECK = 'M9 Exile Order Deck';
const STICKER_DECK = 'R1 Stickered Merge Deck';

async function clickTarget(page: Page, name: string) {
  const target = page.locator('.viewer-seat-area .bf-tile.target-legal', { hasText: name });
  await expect(target).toBeVisible({ timeout: 10000 });
  await target.click();
  const confirm = page.getByRole('button', { name: /^confirm/i });
  if (await confirm.isVisible()) await confirm.click();
}

/** Casts Synthetic Gnawer and merges Synthetic Mutant under it. */
async function castMergedPermanent(page: Page) {
  await clickHandCard(page, 'Synthetic Gnawer');
  await passOnce(page);
  const gnawer = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Gnawer' });
  await expect(gnawer).toBeVisible({ timeout: 10000 });
  await clickHandCard(page, 'Synthetic Mutant');
  const faces = page.getByRole('dialog', { name: /Choose face/ });
  await faces.getByRole('radio', { name: /\(Mutate\)/ }).click();
  await faces.getByRole('button', { name: /confirm/i }).click();
  await clickTarget(page, 'Synthetic Gnawer');
  await passOnce(page);
  const merge = page.getByRole('dialog', { name: /Merge/ });
  await merge.getByRole('radio', { name: /under the creature/ }).click();
  await merge.getByRole('button', { name: /confirm/i }).click();
  await expect(page.locator('.viewer-seat-area .bf-tile.merged')).toHaveCount(1, {
    timeout: 10000,
  });
  // The mutate trigger resolves.
  await passOnce(page);
}

async function life(page: Page, seat: number): Promise<string | undefined> {
  const view = (await currentView(page)) as SeatView | null;
  return view?.players[seat]?.life;
}

test.describe('M6 table UI: mutate and merged permanents', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      MUTATE_DECK,
      ['8 Synthetic Gnawer', '8 Synthetic Mutant', '24 Synthetic Scout'].join('\n'),
    );
    await seedDeck(
      request,
      ORDER_DECK,
      [
        '8 Synthetic Gnawer',
        '8 Synthetic Mutant',
        '8 Synthetic Vanishing',
        '16 Synthetic Scout',
      ].join('\n'),
    );
    await seedDeck(
      request,
      STICKER_DECK,
      [
        '10 Synthetic Gnawer',
        '10 Synthetic Mutant',
        '10 Synthetic Stamper',
        '10 Synthetic Vanishing',
      ].join('\n'),
    );
  });

  test('a mutating creature spell targets a creature on the table and merges over it', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [MUTATE_DECK, MUTATE_DECK], {
      needs: [CARD.gnawer, CARD.mutant],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Gnawer');
    await passOnce(page);
    const gnawer = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Gnawer' });
    await expect(gnawer).toBeVisible({ timeout: 10000 });

    // The card offers its mutate cost as a way to cast it.
    await clickHandCard(page, 'Synthetic Mutant');
    const faces = page.getByRole('dialog', { name: /Choose face/ });
    await expect(faces).toBeVisible({ timeout: 10000 });
    await faces.getByRole('radio', { name: /\(Mutate\)/ }).click();
    await faces.getByRole('button', { name: /confirm/i }).click();

    // The target is a creature on the table: the player clicks it.
    const target = page.locator('.viewer-seat-area .bf-tile.target-legal', {
      hasText: 'Synthetic Gnawer',
    });
    await expect(target).toBeVisible({ timeout: 10000 });
    await takeScreenshot(page, 'm6-mutate-target.png');
    await target.click();
    const confirm = page.getByRole('button', { name: /^confirm/i });
    if (await confirm.isVisible()) await confirm.click();
    await passOnce(page);

    // Over or under is the only question that has no tile.
    const merge = page.getByRole('dialog', { name: /Merge/ });
    await expect(merge).toBeVisible({ timeout: 10000 });
    await takeScreenshot(page, 'm6-mutate-over-or-under.png');
    await merge.getByRole('radio', { name: /over the creature/ }).click();
    await merge.getByRole('button', { name: /confirm/i }).click();

    // One permanent: the top card with the card under it on its tile.
    const merged = page.locator('.viewer-seat-area .bf-tile.merged');
    await expect(merged).toHaveCount(1, { timeout: 10000 });
    await expect(merged).toContainText('Synthetic Mutant');
    await expect(merged.locator('[data-merged-part="Synthetic Gnawer"]')).toBeVisible();
    await expect(merged.locator('.badge-merged')).toHaveText('Merged 2');
    await expect(merged).toContainText('5/5');
    await takeScreenshot(page, 'm6-merged-permanent.png');

    // Whenever it mutates: the trigger gains 2 life.
    await passOnce(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('22');
  });

  test('the player who exiles a merged permanent orders its cards before they return', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [ORDER_DECK, ORDER_DECK], {
      needs: [CARD.gnawer, CARD.mutant, CARD.vanishing],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await castMergedPermanent(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('22');
    await expect(page.getByRole('button', { name: /^pass priority/i })).toBeEnabled();

    await clickHandCard(page, 'Synthetic Vanishing');
    await clickTarget(page, 'Synthetic Gnawer');
    await passOnce(page);

    const order = page.getByRole('dialog', { name: 'Order the exiled cards' });
    await expect(order).toBeVisible({ timeout: 10000 });
    await expect(order).toContainText('from oldest to newest');
    // The table says what it waits for: nobody holds priority while a spell resolves.
    await expect(page.locator('.pass-status')).toContainText(
      `Seat ${(me + 1).toString()} orders the cards`,
    );
    await takeScreenshot(page, 'm9-exile-timestamp-order.png');
    await order.getByRole('radio', { name: /Synthetic Mutant/ }).click();
    await order.getByRole('button', { name: /confirm/i }).click();

    // The two cards come back as two permanents.
    const mine = page.locator('.viewer-seat-area .bf-tile');
    await expect(mine.filter({ hasText: 'Synthetic Mutant' })).toHaveCount(1, { timeout: 10000 });
    await expect(mine.filter({ hasText: 'Synthetic Gnawer' })).toHaveCount(1);
    await expect(page.locator('.viewer-seat-area .bf-tile.merged')).toHaveCount(0);
  });

  test('the owner of a stickered merged permanent picks the card that keeps the stickers', async ({
    page,
  }) => {
    test.setTimeout(150_000);
    const { me } = await startSandboxGame(page, [STICKER_DECK, STICKER_DECK], {
      needs: [CARD.gnawer, CARD.mutant, CARD.stamper, CARD.vanishing],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await castMergedPermanent(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('22');

    await clickHandCard(page, 'Synthetic Stamper');
    await passOnce(page);
    const sheet = page.locator('.sticker-sheet-dialog');
    await sheet.getByRole('radio', { name: /Name sticker: Mighty/ }).click();
    await sheet.getByRole('button', { name: /Confirm/ }).click();
    await page.locator('.viewer-seat-area .bf-tile.merged').click();
    const position = page.locator('.sticker-position-dialog');
    await position.getByRole('radio', { name: 'Synthetic Mighty Gnawer' }).click();
    await position.getByRole('button', { name: /Confirm/ }).click();
    await expect(position).toHaveCount(0);

    await clickHandCard(page, 'Synthetic Vanishing');
    await clickTarget(page, 'Synthetic Mighty Gnawer');
    await passOnce(page);

    const keep = page.getByRole('dialog', { name: 'Keep the stickers' });
    await expect(keep).toBeVisible({ timeout: 10000 });
    await expect(page.locator('.pass-status')).toContainText(
      `Seat ${(me + 1).toString()} chooses the card that keeps the stickers`,
    );
    await takeScreenshot(page, 'sticker-keeper-dialog.png');
    await keep.getByRole('radio', { name: /Synthetic Mutant/ }).click();
    await keep.getByRole('button', { name: /confirm/i }).click();

    const order = page.getByRole('dialog', { name: 'Order the exiled cards' });
    await order.getByRole('radio', { name: /Synthetic Mutant/ }).click();
    await order.getByRole('button', { name: /confirm/i }).click();

    // The card that was picked comes back with the word in its name; the other does not.
    const mine = page.locator('.viewer-seat-area .bf-tile');
    await expect(mine.filter({ hasText: 'Synthetic Mighty Mutant' })).toHaveCount(1, {
      timeout: 10000,
    });
    await expect(mine.filter({ hasText: 'Synthetic Gnawer' })).toHaveCount(1);
    await takeScreenshot(page, 'sticker-keeper-result.png');
  });
});
