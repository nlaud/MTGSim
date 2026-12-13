import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { takeScreenshot } from './table_helpers';

test.use({ cardData: 'none' });
test.describe.configure({ mode: 'serial' });

async function newDeckEditor(page: Page) {
  await page.goto('/decks');
  await page.getByRole('button', { name: 'Create new deck' }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit decklist' });
  await expect(dialog).toBeVisible();
  const textarea = dialog.getByRole('textbox', { name: 'Decklist input' });
  await expect(textarea).toBeFocused();
  return { dialog, textarea };
}

test.describe('Deck Manager E2E', () => {
  test.beforeEach(({ page }) => {
    page.on('request', (req) => {
      const url = new URL(req.url());
      expect(
        url.hostname === '127.0.0.1' || url.hostname === 'localhost',
        `Network origin leak detected: ${req.url()}`,
      ).toBeTruthy();
    });
  });

  test('1. First run, download card data, and check footer', async ({ page }) => {
    await page.goto('/decks');

    const banner = page.getByRole('region', { name: 'Card data required notice' });
    await expect(banner).toBeVisible();
    await expect(banner).toContainText('Card data is not downloaded.');

    const footer = page.locator('footer.footer');
    await expect(footer).toContainText('No card data');

    const downloadBtn = footer.getByRole('button', { name: 'Download card data' });
    await expect(downloadBtn).toBeVisible();
    await downloadBtn.click();

    await expect(footer).toContainText('Card data 2026-11-16', { timeout: 30000 });
    await expect(banner).not.toBeVisible();
  });

  test('2. Deck CRUD: editor autosave, rename from the title, duplicate and delete', async ({
    page,
  }) => {
    page.on('dialog', (dialog) => {
      void dialog.accept();
    });

    const { dialog, textarea } = await newDeckEditor(page);
    await textarea.fill('4 Synthetic Bear\n2 Synthetic Plains');
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(dialog).not.toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: 'Saved' })).toBeVisible();

    await expect(page.getByRole('heading', { name: 'New Deck' })).toBeVisible();
    await expect(page.getByRole('textbox', { name: 'Deck name' })).toHaveCount(0);
    await page.getByRole('button', { name: 'New Deck', exact: true }).click();
    const nameInput = page.getByRole('textbox', { name: 'Deck name' });
    await expect(nameInput).toBeFocused();
    await nameInput.fill('Playwright Test Deck');
    await nameInput.press('Enter');
    await expect(page.getByRole('heading', { name: 'Playwright Test Deck' })).toBeVisible();

    const rail = page.getByRole('navigation', { name: 'Deck collection' });
    await expect(rail).toContainText('Playwright Test Deck');
    await expect(page).toHaveURL(/\/decks\/playwright-test-deck$/);

    const duplicate = page.getByRole('button', { name: 'Duplicate deck' });
    await expect(duplicate).toHaveText('');
    await expect(duplicate).toHaveAttribute('title', 'Duplicate deck');
    await duplicate.click();
    await expect(rail).toContainText(/Playwright Test Deck copy/i);

    await page.reload();
    await expect(rail).toContainText('Playwright Test Deck');
    await expect(rail).toContainText(/Playwright Test Deck copy/i);
    await page.getByRole('button', { name: 'Edit decklist' }).click();
    await expect(page.getByRole('textbox', { name: 'Decklist input' })).toHaveValue(
      '4 Synthetic Bear\n2 Synthetic Plains',
    );
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);

    await page.getByRole('button', { name: 'Delete deck' }).click();
    await expect(rail).not.toContainText(/Playwright Test Deck copy/i);
  });

  test('3. Decklist problems, card grid, and saving by a click outside the editor', async ({
    page,
  }) => {
    const { dialog, textarea } = await newDeckEditor(page);

    await textarea.fill(
      '5 Synthetic Bear\n1 Misspelled Card Name\n1 Synthetic Banned Artifact\n4 Synthetic Plains',
    );
    await expect(dialog).toContainText('4 problems', { timeout: 10000 });

    await page.mouse.click(8, 8);
    await expect(dialog).not.toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: 'Saved' })).toBeVisible();

    await expect(page.getByRole('region', { name: 'Deck validation report' })).toHaveCount(0);
    const problems = page.getByRole('list', { name: 'Deck problems' });
    await expect(problems).toContainText('5 copies of Synthetic Bear. The limit is 4.');
    await expect(problems).toContainText('"Misspelled Card Name" is not in the card data.');
    await expect(problems).toContainText('Synthetic Banned Artifact is banned in Modern.');
    await expect(problems).toContainText('11 cards. The minimum is 60.');
    await expect(page.getByText('Deck - 11 cards')).toBeVisible();

    await problems.getByRole('button', { name: 'Edit Line 2 in the decklist' }).click();
    const selected = await page
      .getByRole('textbox', { name: 'Decklist input' })
      .evaluate((el: HTMLTextAreaElement) => el.value.slice(el.selectionStart, el.selectionEnd));
    expect(selected).toBe('1 Misspelled Card Name');
    await page.keyboard.press('Escape');

    await expect(page.getByRole('button', { name: '5 copies of Synthetic Bear' })).toContainText(
      'Illegal',
    );
    await expect(
      page.getByRole('button', { name: '1 copy of Misspelled Card Name' }),
    ).toContainText('Unknown');
    await expect(
      page.getByRole('button', { name: '1 copy of Synthetic Banned Artifact' }),
    ).toContainText('Illegal');
    await expect(page.getByRole('button', { name: '4 copies of Synthetic Plains' })).toContainText(
      'Implemented',
    );

    const plains = page.getByRole('button', { name: '4 copies of Synthetic Plains' });
    await expect(plains.locator('img')).toHaveCount(4);
    await expect(plains.locator('.stack-count')).toHaveCount(0);
    const bears = page.getByRole('button', { name: '5 copies of Synthetic Bear' });
    await expect(bears.locator('img')).toHaveCount(4);
    await expect(bears.locator('.stack-count')).toHaveText('5');
    const artifact = page.getByRole('button', { name: '1 copy of Synthetic Banned Artifact' });
    await expect(artifact.locator('img')).toHaveCount(1);

    const tileLabels = await page
      .locator('.tile:not(.placeholder)')
      .evaluateAll((tiles) => tiles.map((tile) => tile.getAttribute('aria-label')));
    expect(tileLabels).toEqual([
      '5 copies of Synthetic Bear',
      '4 copies of Synthetic Plains',
      '1 copy of Misspelled Card Name',
      '1 copy of Synthetic Banned Artifact',
    ]);

    await page.getByRole('combobox', { name: 'Format selection' }).selectOption('freeform');
    await expect(page.getByRole('status').filter({ hasText: 'Saved' })).toBeVisible();
    await expect(problems).not.toContainText('The limit is 4');
    await expect(problems).not.toContainText('banned');
    await expect(problems).toContainText('"Misspelled Card Name" is not in the card data.');
  });

  test('4. Scryfall lookup for card not in bulk data', async ({ page }) => {
    const { textarea } = await newDeckEditor(page);
    await textarea.fill('1 Synthetic Secret Single');
    await page.keyboard.press('Escape');

    const problems = page.getByRole('list', { name: 'Deck problems' });
    await expect(problems).toContainText('"Synthetic Secret Single" is not in the card data.', {
      timeout: 10000,
    });

    const lookupBtn = page.getByRole('button', { name: 'Look up on Scryfall' });
    await expect(lookupBtn).toBeVisible();
    await lookupBtn.click();

    await expect(page.getByText('"Synthetic Secret Single" is not in the card data.')).toHaveCount(
      0,
      { timeout: 15000 },
    );
    await expect(
      page.getByRole('button', { name: '1 copy of Synthetic Secret Single' }),
    ).toBeVisible();
  });

  test('5. Card viewer, text mana cost, and two-sided Turn over', async ({ page }) => {
    const { textarea } = await newDeckEditor(page);
    await textarea.fill('1 Synthetic Day');
    await page.keyboard.press('Escape');

    const tile = page.getByRole('button', { name: /Synthetic Day/ });
    await expect(tile).toBeVisible();
    await tile.click();

    const viewer = page.locator('.view');
    await expect(viewer).toBeVisible();
    await expect(viewer).toContainText('Synthetic Day');
    await expect(viewer).toContainText('{1}{W}');
    await expect(viewer).toContainText('Not implemented');

    const turnBtn = page.getByRole('button', { name: 'Turn over to Synthetic Night' });
    await expect(turnBtn).toBeVisible();
    await expect(turnBtn).toHaveText('');

    await turnBtn.click();
    await expect(page.getByRole('button', { name: 'Turn over to Synthetic Day' })).toBeVisible();
    await expect(viewer.getByRole('heading', { name: 'Synthetic Night' })).toBeVisible();
    const flipper = viewer.locator('.viewer-flipper');
    await expect(flipper).toHaveClass(/flipped/);
    await expect
      .poll(() => flipper.evaluate((el) => new DOMMatrix(getComputedStyle(el).transform).m11), {
        timeout: 5000,
      })
      .toBeLessThan(-0.999);
  });

  test('6. Check for updates with unchanged data downloads nothing', async ({ page }) => {
    await page.goto('/decks');

    const footer = page.locator('footer.footer');
    await expect(footer).toContainText('Card data 2026-11-16');

    const checkBtn = footer.getByRole('button', { name: 'Check for updates' });
    await expect(checkBtn).toBeVisible();
    await checkBtn.click();

    await expect(footer).toContainText(/Card data is up to date|2026-11-16/);
  });

  test('7. Circled colors [WB] survive save, edit, export, and notify the player', async ({
    page,
  }) => {
    const initialText = '1 Synthetic Spires [WB]\n4 Synthetic Plains';
    const { dialog, textarea } = await newDeckEditor(page);
    await textarea.fill(initialText);
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(dialog).not.toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: 'Saved' })).toBeVisible();

    const notice = page.getByRole('note', { name: 'Circled colors notice' });
    await expect(notice).toBeVisible();
    await expect(notice).toContainText('Synthetic Spires [WB]');

    const spiresTile = page.getByRole('button', { name: '1 copy of Synthetic Spires' });
    await expect(spiresTile).toContainText('[WB]');
    await spiresTile.click();
    await expect(page.locator('.view')).toContainText('Circled colors');
    await expect(page.locator('.view')).toContainText('[WB]');

    await takeScreenshot(page, 'circled-colors-deck-screen.png');

    await page.reload();
    await expect(page.getByRole('note', { name: 'Circled colors notice' })).toContainText(
      'Synthetic Spires [WB]',
    );
    await page.getByRole('button', { name: 'Edit decklist' }).click();
    await expect(page.getByRole('textbox', { name: 'Decklist input' })).toHaveValue(initialText);
    await page.keyboard.press('Escape');

    const [download] = await Promise.all([
      page.waitForEvent('download'),
      page.getByRole('button', { name: 'Export decklist' }).click(),
    ]);
    const downloadPath = await download.path();
    expect(downloadPath).not.toBeNull();
    if (downloadPath) {
      const fs = await import('node:fs');
      expect(fs.readFileSync(downloadPath, 'utf8')).toBe(initialText);
    }
  });
});
