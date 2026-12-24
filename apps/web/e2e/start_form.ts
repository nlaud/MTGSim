import { expect } from '@playwright/test';
import type { Locator, Page } from '@playwright/test';

export function deckTiles(page: Page): Locator {
  return page.getByRole('group', { name: 'Decks' });
}

export async function openMore(page: Page): Promise<void> {
  const more = page.getByRole('button', { name: 'More', exact: true });
  if ((await more.getAttribute('aria-expanded')) !== 'true') await more.click();
}

export async function addDeck(page: Page, name: string): Promise<void> {
  await page.getByRole('button', { name: 'Add a deck' }).click();
  await page
    .getByRole('dialog', { name: 'Choose a deck' })
    .getByRole('button', { name, exact: true })
    .first()
    .click();
  await expect(page.getByRole('dialog', { name: 'Choose a deck' })).toBeHidden();
}

export async function chooseDecks(page: Page, names: string[]): Promise<void> {
  const tiles = deckTiles(page);
  await expect(tiles).toBeVisible();
  const remove = tiles.getByRole('button', { name: /^Remove / });
  while ((await remove.count()) > 0) await remove.first().click();
  for (const name of names) await addDeck(page, name);
}

export async function fillStartForm(
  page: Page,
  decks: string[],
  options: { seed?: number | string; format?: string } = {},
): Promise<void> {
  await chooseDecks(page, decks);
  if (options.format !== undefined || options.seed !== undefined) await openMore(page);
  if (options.format !== undefined) await page.getByLabel('Format').selectOption(options.format);
  if (options.seed !== undefined) await page.getByLabel('Seed').fill(options.seed.toString());
}
