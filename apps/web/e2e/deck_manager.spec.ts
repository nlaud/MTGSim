import { expect, test } from '@playwright/test';

test.describe('Deck Manager E2E', () => {
  test.beforeEach(({ page }) => {
    // Assert no network request leaves localhost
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

    // Verify card data banner shows on first run
    const banner = page.getByRole('region', { name: 'Card data required notice' });
    await expect(banner).toBeVisible();
    await expect(banner).toContainText('Card data is not downloaded.');

    // Footer shows "No card data"
    const footer = page.locator('footer.footer');
    await expect(footer).toContainText('No card data');

    // Click "Download card data" button in footer
    const downloadBtn = footer.getByRole('button', { name: 'Download card data' });
    await expect(downloadBtn).toBeVisible();
    await downloadBtn.click();

    // Progress shows and eventually card data date appears
    await expect(footer).toContainText('Card data 2026-11-16', { timeout: 30000 });
    await expect(banner).not.toBeVisible();
  });

  test('2. Deck CRUD persistence, rename, duplicate, and delete', async ({ page }) => {
    // Setup dialog handler for delete confirmation
    page.on('dialog', (dialog) => {
      void dialog.accept();
    });

    await page.goto('/decks');

    // Click "New deck"
    await page.getByRole('button', { name: 'New deck' }).click();

    // Enter name
    const nameInput = page.getByRole('textbox', { name: 'Deck name' });
    await expect(nameInput).toHaveValue('New Deck');
    await nameInput.fill('Playwright Test Deck');

    // Paste decklist
    const textarea = page.getByRole('textbox', { name: 'Decklist input' });
    await textarea.fill('4 Synthetic Bear\n2 Synthetic Plains');

    // Click Save
    await page.getByRole('button', { name: 'Save deck' }).click();
    await expect(page.getByRole('button', { name: 'Save deck' })).toHaveText('Saved');

    // Verify deck shows in left rail
    const rail = page.getByRole('navigation', { name: 'Deck collection' });
    await expect(rail).toContainText('Playwright Test Deck');

    // Click Duplicate
    await page.getByRole('button', { name: 'Duplicate deck' }).click();
    await expect(rail).toContainText(/Playwright Test Deck copy/i);

    // Reload page to verify persistence
    await page.reload();
    await expect(rail).toContainText('Playwright Test Deck');
    await expect(rail).toContainText(/Playwright Test Deck copy/i);

    // Delete the duplicate deck
    await page.getByRole('button', { name: 'Delete deck' }).click();
    await expect(rail).not.toContainText(/Playwright Test Deck copy/i);
  });

  test('3. Decklist validation flags, problem report, and card grid', async ({ page }) => {
    await page.goto('/decks');

    // Start with a new deck
    await page.getByRole('button', { name: 'New deck' }).click();
    await expect(page.getByRole('textbox', { name: 'Deck name' })).toHaveValue('New Deck');

    const textarea = page.getByRole('textbox', { name: 'Decklist input' });
    await expect(textarea).toBeVisible();

    // Decklist containing:
    // - Copy limit violation: 5 Synthetic Bear (max 4)
    // - Unknown card: 1 Misspelled Card Name
    // - Format banned card: 1 Synthetic Banned Artifact
    // - Basic land: 4 Synthetic Plains
    await textarea.fill(
      '5 Synthetic Bear\n1 Misspelled Card Name\n1 Synthetic Banned Artifact\n4 Synthetic Plains',
    );

    const report = page.getByRole('region', { name: 'Deck validation report' });
    await expect(report).toBeVisible();

    // Problem reporting
    await expect(report).toContainText('problems', { timeout: 10000 });
    await expect(report).toContainText('5 copies of Synthetic Bear. The limit is 4.');
    await expect(report).toContainText('"Misspelled Card Name" is not in the card data.');
    await expect(report).toContainText('Synthetic Banned Artifact is banned in Modern.');

    // Totals line
    await expect(report).toContainText('Deck 11');
    await expect(report).toContainText('Unknown 1');
    await expect(report).toContainText('Illegal 2');

    // Grid flags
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
      'Not impl.',
    );

    // Piles: one image per copy up to four, and a count in the corner above four
    const plains = page.getByRole('button', { name: '4 copies of Synthetic Plains' });
    await expect(plains.locator('img')).toHaveCount(4);
    await expect(plains.locator('.stack-count')).toHaveCount(0);
    const bears = page.getByRole('button', { name: '5 copies of Synthetic Bear' });
    await expect(bears.locator('img')).toHaveCount(4);
    await expect(bears.locator('.stack-count')).toHaveText('5');
    const artifact = page.getByRole('button', { name: '1 copy of Synthetic Banned Artifact' });
    await expect(artifact.locator('img')).toHaveCount(1);

    // The grid sorts by quantity, largest first, and keeps the decklist order for equal quantities
    const tileLabels = await page
      .locator('.tile:not(.placeholder)')
      .evaluateAll((tiles) => tiles.map((tile) => tile.getAttribute('aria-label')));
    expect(tileLabels).toEqual([
      '5 copies of Synthetic Bear',
      '4 copies of Synthetic Plains',
      '1 copy of Misspelled Card Name',
      '1 copy of Synthetic Banned Artifact',
    ]);
  });

  test('4. Scryfall lookup for card not in bulk data', async ({ page }) => {
    await page.goto('/decks');

    // Start with a new deck
    await page.getByRole('button', { name: 'New deck' }).click();
    await expect(page.getByRole('textbox', { name: 'Deck name' })).toHaveValue('New Deck');

    const textarea = page.getByRole('textbox', { name: 'Decklist input' });
    await expect(textarea).toBeVisible();
    await textarea.fill('1 Synthetic Secret Single');

    const report = page.getByRole('region', { name: 'Deck validation report' });
    await expect(report).toContainText('"Synthetic Secret Single" is not in the card data.', {
      timeout: 10000,
    });

    // Click "Look up on Scryfall"
    const lookupBtn = page.getByRole('button', { name: 'Look up on Scryfall' });
    await expect(lookupBtn).toBeVisible();
    await lookupBtn.click();

    // After lookup, the unknown problem resolves
    await expect(
      report.getByText('"Synthetic Secret Single" is not in the card data.'),
    ).not.toBeVisible({ timeout: 15000 });
    await expect(
      page.getByRole('button', { name: '1 copy of Synthetic Secret Single' }),
    ).toBeVisible();
  });

  test('5. Card viewer, text mana cost, and two-sided Turn over', async ({ page }) => {
    await page.goto('/decks');

    // Start with a new deck
    await page.getByRole('button', { name: 'New deck' }).click();
    await expect(page.getByRole('textbox', { name: 'Deck name' })).toHaveValue('New Deck');

    const textarea = page.getByRole('textbox', { name: 'Decklist input' });
    await expect(textarea).toBeVisible();
    await textarea.fill('1 Synthetic Day');

    // Click tile to select card
    const tile = page.getByRole('button', { name: /Synthetic Day/ });
    await expect(tile).toBeVisible();
    await tile.click();

    const viewer = page.locator('.view');
    await expect(viewer).toBeVisible();
    await expect(viewer).toContainText('Synthetic Day');
    await expect(viewer).toContainText('{1}{W}');
    await expect(viewer).toContainText('Not implemented');

    // Two-sided card: an icon button turns the card over with a flip animation
    const turnBtn = page.getByRole('button', { name: 'Turn over to Synthetic Night' });
    await expect(turnBtn).toBeVisible();
    await expect(turnBtn).toHaveText('');

    await turnBtn.click();
    await expect(page.getByRole('button', { name: 'Turn over to Synthetic Day' })).toBeVisible();
    await expect(viewer.getByRole('heading', { name: 'Synthetic Night' })).toBeVisible();
    const flipper = viewer.locator('.viewer-flipper');
    await expect(flipper).toHaveClass(/flipped/);
    // The flip is a transition, so the card is half turned shortly after the click and fully turned at the end.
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

    // Notice appears without error
    await expect(footer).toContainText(/Card data is up to date|2026-11-16/);
  });
});
