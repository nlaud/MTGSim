import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  passToOwnMain,
  passUntilRequest,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'library-actions';
const DECK = 'Verify Library Actions Deck';
const DUNGEON_DECK = 'Verify Vault Dungeon Deck';

async function castAndWaitForDialog(page: Page, cardName: string, kind: string) {
  await clickHandCard(page, cardName);
  await passUntilRequest(page, kind);
}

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
      '20 Synthetic Forest',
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
