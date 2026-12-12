import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'card-faces';
const MASK_DECK = 'Verify Mask Deck';
const DAWN_DECK = 'Verify Dawn Deck';
const BURST_DECK = 'Verify Burst Deck';
const MELD_DECK = 'Verify Meld Deck';
const MUTATE_DECK = 'Verify Mutate Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, MASK_DECK, '32 Synthetic Forest\n8 Synthetic Maskling');
  await seedDeck(request, DAWN_DECK, '40 Synthetic Dawn // Synthetic Dusk');
  await seedDeck(request, BURST_DECK, '40 Synthetic Burst // Synthetic Haven');
  await seedDeck(request, MELD_DECK, '20 Synthetic Hound\n20 Synthetic Hunter');
  await seedDeck(
    request,
    MUTATE_DECK,
    '8 Synthetic Gnawer\n8 Synthetic Mutant\n24 Synthetic Scout',
  );
});

async function sitDown(page: Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

const board = (page: Page) => page.locator('.viewer-seat-area');

test('a card cast face down, its back on the table, and turning it face up', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [MASK_DECK, MASK_DECK], {
    needs: [CARD.maskling, [CARD.forest, 4]],
  });
  for (let i = 0; i < 4; i++) await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Maskling');
  const dialog = page.getByRole('dialog', { name: /Choose face/ });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'face-down-choice',
    'A card that can be cast face down asks how to cast it.',
    dialog,
  );
  await dialog.getByRole('radio', { name: /Face down/ }).click();
  await dialog
    .getByRole('button', { name: /confirm|choose|cast/i })
    .first()
    .click();
  await page
    .getByRole('button', { name: /auto.?pay|pay/i })
    .first()
    .click();
  await passOnce(page);
  const faceDown = page.locator('.viewer-seat-area .bf-tile.face-down');
  await expect(faceDown).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'face-down',
    'A face-down 2/2 shows a card back. It glows, since it can be turned face up.',
    board(page),
  );
  await hoverShot(
    page,
    FEATURE,
    'face-down-hover',
    'Its controller sees the real card in the zoom, with the cost to turn it face up.',
    faceDown,
    page.locator('.table-screen'),
  );
  await faceDown.click();
  await expect(page.locator('.viewer-seat-area .bf-tile.face-down')).toHaveCount(0, {
    timeout: 10000,
  });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'turned-face-up', 'A click turns it face up.', board(page));
});

test('a transforming card and its back face', async ({ page }) => {
  const { me } = await startSandboxGame(page, [DAWN_DECK, DAWN_DECK]);
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Dawn');
  await passOnce(page);
  const dawn = tile(page, 'viewer', 'Synthetic Dawn');
  await expect(dawn).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'transform-front',
    'A transforming card on its front face.',
    board(page),
  );
  await hoverShot(
    page,
    FEATURE,
    'transform-hover',
    'The zoom of a two-sided card shows both faces.',
    dawn,
    page.locator('.table-screen'),
  );
  await dawn.click();
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Dusk')).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'transform-back',
    'After it transforms, the tile shows the back face and its power.',
    board(page),
  );
});

test('a modal double-faced card asks which face to play', async ({ page }) => {
  const { me } = await startSandboxGame(page, [BURST_DECK, BURST_DECK]);
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Burst');
  const dialog = page.getByRole('dialog', { name: /Choose face/i });
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'mdfc-choice',
    'A modal double-faced card asks for the face: the spell or the land.',
    dialog,
  );
  await hoverShot(
    page,
    FEATURE,
    'mdfc-option-hover',
    'The hover state of a face in the list.',
    dialog.getByRole('radio').last(),
    dialog,
  );
});

test('two cards meld into one permanent', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [MELD_DECK, MELD_DECK], {
    needs: [CARD.hound, CARD.hunter],
  });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Hound');
  await passOnce(page);
  await clickHandCard(page, 'Synthetic Hunter');
  await passOnce(page);
  const hound = tile(page, 'viewer', 'Synthetic Hound');
  await expect(hound).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'meld-before',
    'The two halves of a meld pair on the table.',
    board(page),
  );
  await hound.click();
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Chimera')).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'meld-after',
    'Melded, they show as the one combined card.',
    board(page),
  );
});

test('a mutating creature merges over another', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [MUTATE_DECK, MUTATE_DECK], {
    needs: [CARD.gnawer, CARD.mutant],
  });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Gnawer');
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Gnawer')).toBeVisible({ timeout: 10000 });
  await clickHandCard(page, 'Synthetic Mutant');
  const faces = page.getByRole('dialog', { name: /Choose face/ });
  await faces.getByRole('radio', { name: /\(Mutate\)/ }).click();
  await faces.getByRole('button', { name: /confirm/i }).click();
  const target = page.locator('.viewer-seat-area .bf-tile.target-legal', {
    hasText: 'Synthetic Gnawer',
  });
  await expect(target).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'mutate-target', 'A mutating spell targets a creature on the table.');
  await target.click();
  const confirm = page.getByRole('button', { name: /^confirm/i });
  if (await confirm.isVisible()) await confirm.click();
  await passOnce(page);
  const merge = page.getByRole('dialog', { name: /Merge/ });
  await expect(merge).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'merge-choice',
    'As it resolves, it asks to go over or under the creature.',
    merge,
  );
  await merge.getByRole('radio', { name: /under the creature/ }).click();
  await merge.getByRole('button', { name: /confirm/i }).click();
  const merged = page.locator('.viewer-seat-area .bf-tile.merged');
  await expect(merged).toHaveCount(1, { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'merged',
    'The merged permanent shows the cards under it.',
    board(page),
  );
  await hoverShot(
    page,
    FEATURE,
    'merged-hover',
    'The zoom of a merged permanent.',
    merged,
    page.locator('.table-screen'),
  );
});
