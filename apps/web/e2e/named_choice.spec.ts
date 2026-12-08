import { expect, test } from '@playwright/test';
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

const DECK = 'R3 Named Choice Deck';
const PAY_DECK = 'R3 Pay Life Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['10 Synthetic Prism', '10 Synthetic Banner', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    PAY_DECK,
    ['10 Synthetic Grotto', '10 Synthetic Mass', '20 Synthetic Forest'].join('\n'),
  );
});

test('a permanent that chooses a color as it enters asks for it, and its mana ability uses it', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [
      [CARD.prism, 1],
      [CARD.forest, 1],
    ],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Prism');
  // The artifact costs nothing; passing priority resolves it, and it asks for its color.
  await passOnce(page);
  const dialog = page.locator('.named-choice-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Choose a color');
  await expect(dialog).toContainText('Synthetic Prism');
  await takeScreenshot(page, 'named-choice-color.png');
  await dialog.getByRole('button', { name: 'Red' }).click();
  await expect(dialog).toBeHidden();

  // Its mana ability now makes red mana.
  const prism = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Prism' });
  await expect(prism).toBeVisible({ timeout: 10000 });
  await expect(prism.locator('.badge-chosen')).toHaveText('Chosen: Red');
  await takeScreenshot(page, 'chosen-badge-color.png');
  await prism.click();
  await page.locator('.ability-menu .ability-item', { hasText: 'Mana' }).click();
  await expect(page.locator('.mana-pool-display .mana-r')).toHaveText('1R', { timeout: 10000 });
});

test('a permanent that chooses between two words as it enters asks which word', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [
      [CARD.banner, 1],
      [CARD.forest, 1],
    ],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Banner');
  await passOnce(page);
  const dialog = page.locator('.named-choice-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Choose a word');
  await expect(dialog.getByRole('button', { name: 'Sun' })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Moon' })).toBeVisible();
  await takeScreenshot(page, 'named-choice-words.png');
  await dialog.getByRole('button', { name: 'Sun' }).click();
  await expect(dialog).toBeHidden();
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Banner' }),
  ).toBeVisible({ timeout: 10000 });
});

test('a land that may be paid for with life as it enters asks whether to pay', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [PAY_DECK, PAY_DECK], {
    needs: [[CARD.grotto, 1]],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Grotto');
  const dialog = page.locator('.named-choice-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Pay the cost?');
  await expect(dialog.getByRole('button', { name: 'Pay', exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Do not pay' })).toBeVisible();
  await takeScreenshot(page, 'named-choice-pay-life.png');
  await dialog.getByRole('button', { name: 'Do not pay' }).click();
  await expect(dialog).toBeHidden();
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Grotto' }),
  ).toBeVisible({ timeout: 10000 });
});

test('a creature that pays any amount of life as it enters asks how much', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [PAY_DECK, PAY_DECK], {
    needs: [[CARD.mass, 1]],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Mass');
  await passOnce(page);
  const dialog = page.locator('.x-value-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Pay life');
  await dialog.getByLabel('Life', { exact: true }).fill('6');
  await expect(dialog).toContainText('Pay 6');
  await takeScreenshot(page, 'pay-life-as-it-enters.png');
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
  const mass = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Mass' });
  await expect(mass).toBeVisible({ timeout: 10000 });
  await expect(mass).toContainText('6/6');
});
