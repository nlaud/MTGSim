import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'F1 Named Search Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Censor',
      '10 Synthetic Kinship',
      '10 Synthetic Shapeling',
      '10 Synthetic Forest',
    ].join('\n'),
  );
});

/** Casts a permanent that costs nothing and returns the dialog that asks for its choice. */
async function castAndWaitForChoice(page: Page, card: number, name: string) {
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [card] });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, name);
  await passOnce(page);
  const dialog = page.locator('.named-choice-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  return dialog;
}

test('a card name is searched in the card database, and an invented name is refused', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const dialog = await castAndWaitForChoice(page, CARD.censor, 'Synthetic Censor');
  await expect(dialog).toContainText('Choose a card name');
  const field = dialog.getByRole('textbox', { name: 'Card name' });
  await expect(field).toBeFocused();

  // A name that no card has: the server refuses it and the question stays.
  await field.fill('Synthetic Nonsense Name');
  await expect(dialog.getByRole('status')).toHaveText('No card name fits.');
  await field.press('Enter');
  await expect(dialog.getByRole('alert')).toBeVisible({ timeout: 10000 });
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  // The game stays on the table: only the question says why.
  await expect(page.locator('.table-screen')).toBeVisible();
  await expect(page.locator('.table-notice-text')).toHaveCount(0);
  await takeScreenshot(page, 'named-search-refused.png');

  // The choice asks for a creature card name, so lands are not offered.
  await field.fill('Synthetic Fo');
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  await expect(dialog.getByRole('status')).toHaveText('No card name fits.');

  await field.fill('Synthetic Gh');
  const suggestion = dialog.getByRole('button', { name: /Synthetic Ghoul/ });
  await expect(suggestion).toBeVisible({ timeout: 10000 });
  await takeScreenshot(page, 'named-search-suggestions.png');
  await suggestion.click();
  await expect(dialog).toBeHidden();
  const censor = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Censor' });
  await expect(censor).toBeVisible({ timeout: 10000 });
  // The whole table can read the chosen name on the permanent, within its tile.
  const badge = censor.locator('.badge-chosen');
  await expect(badge).toHaveText('Chosen: Synthetic Ghoul');
  const tileBox = await censor.boundingBox();
  const badgeBox = await badge.boundingBox();
  expect(badgeBox?.x).toBeGreaterThanOrEqual(tileBox?.x ?? Infinity);
  await takeScreenshot(page, 'chosen-badge-name.png');
});

test('a creature type is found by typing part of it', async ({ page }) => {
  test.setTimeout(120_000);
  const dialog = await castAndWaitForChoice(page, CARD.kinship, 'Synthetic Kinship');
  await expect(dialog).toContainText('Choose a creature type');
  const field = dialog.getByRole('textbox', { name: 'Creature type' });
  await expect(field).toBeFocused();
  await takeScreenshot(page, 'named-creature-types.png');

  await field.fill('gob');
  const goblin = dialog.getByRole('button', { name: 'Goblin', exact: true });
  await expect(goblin).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Zombie', exact: true })).toHaveCount(0);
  await takeScreenshot(page, 'named-creature-types-filtered.png');
  await goblin.click();
  await expect(dialog).toBeHidden();
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Kinship' }),
  ).toBeVisible({ timeout: 10000 });
});

test('a creature choosing characteristics on entry updates its power and toughness', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const dialog = await castAndWaitForChoice(page, CARD.shapeling, 'Synthetic Shapeling');
  await expect(dialog).toContainText('Choose characteristics');
  await expect(dialog.getByRole('button', { name: '3/3' })).toBeVisible();
  await expect(dialog.getByRole('button', { name: '1/5' })).toBeVisible();
  // The text sits in the middle of its button.
  const offset = await dialog.getByRole('button', { name: '3/3' }).evaluate((button) => {
    const range = document.createRange();
    range.selectNodeContents(button);
    const text = range.getBoundingClientRect();
    const box = button.getBoundingClientRect();
    return text.left + text.width / 2 - (box.left + box.width / 2);
  });
  expect(Math.abs(offset)).toBeLessThan(0.6);
  await takeScreenshot(page, 'named-characteristics.png');
  await dialog.getByRole('button', { name: '1/5' }).click();
  await expect(dialog).toBeHidden();
  const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Shapeling' });
  await expect(tile).toBeVisible({ timeout: 10000 });
  await expect(tile.locator('.pt')).toHaveText('1/5');
});
