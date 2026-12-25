import type { Locator, Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  makeTokens,
  moveCard,
  passToOwnMain,
  passUntilRequest,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'library-actions';
const DECK = 'Verify Library Actions Deck';
const AURA_DECK = 'Verify Library Aura Deck';
const DUNGEON_DECK = 'Verify Vault Dungeon Deck';

async function castAndWaitForDialog(page: Page, cardName: string, kind: string) {
  await clickHandCard(page, cardName);
  await passUntilRequest(page, kind);
}

async function dragOnto(page: Page, from: Locator, to: Locator) {
  const start = await from.boundingBox();
  const end = await to.boundingBox();
  if (!start || !end) throw new Error('a card to drag is not on screen');
  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 3);
  await page.mouse.down();
  await page.mouse.move(end.x + end.width / 2, end.y + end.height / 3, { steps: 25 });
}

const nameOf = async (slot: Locator) =>
  (await slot.getAttribute('aria-label'))?.split(',')[0] ?? '';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Scryer',
      '10 Synthetic Surveiler',
      '10 Synthetic Searcher',
      '10 Synthetic Looker',
      '10 Synthetic Shuffler',
      '10 Synthetic Sifter',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    AURA_DECK,
    [
      '10 Synthetic Binder',
      '10 Synthetic Recluse',
      '10 Synthetic Rampart',
      '30 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    DUNGEON_DECK,
    ['20 Synthetic Delver', '20 Synthetic Forest', 'Sideboard', '1 Synthetic Vault'].join('\n'),
  );
});

test('scry dialog: opens clean with hover state on buttons', async ({ page }) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [[CARD.scryer, 1]],
  });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Scryer', 'arrangeLibraryTop');
  const dialog = page.getByRole('dialog', { name: 'Scry 2' });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await expect(dialog.locator(':focus-visible')).toHaveCount(0);
  await shot(page, FEATURE, 'scry-open', 'Scry 2 dialog as it opens with cards face up.', dialog);
  const bottomBtn = dialog.getByRole('button', { name: /on bottom/ }).first();
  await hoverShot(
    page,
    FEATURE,
    'scry-bottom-hover',
    'Hover state on the Bottom button inside Scry 2.',
    bottomBtn,
    dialog,
  );
  await bottomBtn.click();
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('search dialog: opens clean, filters, and lets a player choose cards', async ({ page }) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [[CARD.searcher, 1]],
  });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Searcher', 'chooseLibraryCards');
  const dialog = page.getByRole('dialog', { name: 'Search the library' });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'search-open',
    'Search the library dialog with cards face up in a row.',
    dialog,
  );
  const card = dialog.getByRole('button', { name: /Synthetic Forest/ }).first();
  await hoverShot(
    page,
    FEATURE,
    'search-card-hover',
    'Hover state on a selectable card in the search dialog.',
    card,
    dialog,
  );
  await card.click();
  await shot(
    page,
    FEATURE,
    'search-selected',
    'Search dialog with one card selected and Confirm enabled.',
    dialog,
  );
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('an Aura found in the library goes on a creature with shroud that is clicked on the table', async ({
  page,
}) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [AURA_DECK, AURA_DECK], {
    needs: [
      [CARD.binder, 1],
      [CARD.recluse, 1],
    ],
  });
  await moveCard(page, CARD.recluse, 'hand', 'battlefield', me);
  await makeTokens(page, 'Synthetic Ox', 1 - me, '1');
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Binder', 'chooseLibraryCards');
  const dialog = page.getByRole('dialog', { name: 'Search the library' });
  await dialog
    .getByRole('button', { name: /Synthetic Rampart/ })
    .first()
    .click();
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
  await page.mouse.move(5, 5);
  const host = tile(page, 'viewer', 'Synthetic Recluse');
  await expect(host).toBeVisible();
  await shot(
    page,
    FEATURE,
    'aura-host',
    'The Aura asks for a creature on the table, also one with shroud.',
  );
  await hoverShot(page, FEATURE, 'aura-host-hover', 'Hover on the creature with shroud.', host);
  await host.click();
  await expect(
    page.locator('.viewer-seat-area .bf-attach', { hasText: 'Synthetic Rampart' }),
  ).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'aura-attached', 'The Aura is on the creature with shroud.');
});

test('surveil dialog: opens clean with Graveyard buttons', async ({ page }) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [[CARD.surveiler, 1]],
  });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Surveiler', 'arrangeLibraryTop');
  const dialog = page.getByRole('dialog', { name: 'Surveil 2' });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await expect(dialog.locator(':focus-visible')).toHaveCount(0);
  await shot(
    page,
    FEATURE,
    'surveil-open',
    'Surveil 2 dialog with Top and Graveyard buttons.',
    dialog,
  );
  const gyBtn = dialog.getByRole('button', { name: /on graveyard/ }).first();
  await gyBtn.click();
  await shot(
    page,
    FEATURE,
    'surveil-marked-graveyard',
    'Surveil 2 dialog with one card marked for the graveyard.',
    dialog,
  );
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('dungeon room with scry opens the scry dialog', async ({ page }) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DUNGEON_DECK, DUNGEON_DECK], {
    needs: [[CARD.delver, 1]],
  });
  await takeSeat(page, me);
  await castAndWaitForDialog(page, 'Synthetic Delver', 'arrangeLibraryTop');
  const dialog = page.getByRole('dialog', { name: 'Scry 2' });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'dungeon-scry-room',
    'Entering a dungeon room that scries opens the Scry 2 dialog.',
    dialog,
  );
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('scry cards are put in order with a drag and with the keyboard', async ({ page }) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.scryer, 1]] });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Scryer', 'arrangeLibraryTop');
  const dialog = page.getByRole('dialog', { name: 'Scry 2' });
  await expect(dialog).toBeVisible();
  const slots = dialog.locator('.library-card-slot');
  await page.keyboard.press('Tab');
  await slots.first().focus();
  await page.keyboard.press('Alt+ArrowRight');
  await expect(slots.nth(1)).toBeFocused();
  await shot(
    page,
    FEATURE,
    'scry-keyboard',
    'Alt and the right arrow key moved the focused card one place down.',
    dialog,
  );
  await page.keyboard.press('Alt+ArrowRight');
  await expect(slots.nth(1)).toHaveAttribute('aria-label', /, Bottom$/);
  await clip(
    page,
    FEATURE,
    'scry-drag',
    'A card dragged from the bottom side to the top side of the library.',
    async () => {
      await dragOnto(page, slots.nth(1), slots.nth(0));
      await page.mouse.up();
    },
    600,
    dialog,
  );
  await expect(slots.nth(0)).toHaveAttribute('aria-label', /, Top 1$/);
  await dialog.getByRole('button', { name: 'All bottom' }).click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'scry-all-bottom',
    'Both cards go to the bottom, and the top side shows an empty place.',
    dialog,
  );
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('cards that go back on top in any order are dragged, then a shuffle is offered', async ({
  page,
}) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.shuffler, 1]] });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Shuffler', 'arrangeLibraryTop');
  const dialog = page.getByRole('dialog', { name: 'Put cards back in any order' });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'any-order-open', 'Six cards to put back on top.', dialog);
  const slots = dialog.locator('.library-card-slot');
  await hoverShot(
    page,
    FEATURE,
    'any-order-hover',
    'Hover state on a card that can be moved.',
    slots.nth(1),
    dialog,
  );
  const last = await nameOf(slots.nth(5));
  await clip(
    page,
    FEATURE,
    'any-order-drag',
    'The last card is dragged to the first place and the others make room.',
    async () => {
      await dragOnto(page, slots.nth(5), slots.nth(0));
      await shot(page, FEATURE, 'any-order-dragging', 'A card in the middle of a drag.', dialog);
      await page.mouse.up();
    },
    600,
    dialog,
  );
  await expect(slots.nth(0)).toHaveAttribute('aria-label', `${last}, Top 1`);
  await page.setViewportSize({ width: 1024, height: 700 });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'any-order-narrow', 'The same dialog in a small window.');
  await page.setViewportSize({ width: 800, height: 700 });
  const held = await nameOf(slots.nth(0));
  const row = await dialog.locator('.library-card-row').boundingBox();
  if (!row) throw new Error('The row of cards has no box');
  await clip(
    page,
    FEATURE,
    'any-order-edge-scroll',
    'A card held at the edge scrolls the row to the cards that did not fit.',
    async () => {
      await dragOnto(page, slots.nth(0), slots.nth(2));
      await page.mouse.move(row.x + row.width - 12, row.y + row.height / 2, { steps: 8 });
      await expect(slots.nth(5)).toHaveAttribute('aria-label', `${held}, Top 6`);
      await expect(slots.nth(4)).toBeInViewport({ ratio: 0.99 });
      await shot(
        page,
        FEATURE,
        'any-order-scrolled',
        'The row at its end, during the drag.',
        dialog,
      );
      await page.mouse.up();
    },
    600,
    dialog,
  );
  await expect(slots.nth(5)).toHaveAttribute('aria-label', `${held}, Top 6`);
  await page.setViewportSize({ width: 1600, height: 900 });
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await passUntilRequest(page, 'chooseOptional');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'may-shuffle', 'The offer to shuffle after the cards went back.');
});

test('the rest goes on the bottom in the order the player chooses', async ({ page }) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.sifter, 1]] });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await castAndWaitForDialog(page, 'Synthetic Sifter', 'chooseLibraryCards');
  const pick = page.locator('.library-action-dialog');
  for (const place of [0, 1, 2]) await pick.locator('.card-choice').nth(place).click();
  await pick.getByRole('button', { name: 'Confirm' }).click();
  const dialog = page.getByRole('dialog', { name: 'Order cards on the bottom' });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'bottom-order-open',
    'The rest of the cards to put on the bottom.',
    dialog,
  );
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});
