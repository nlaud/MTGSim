import { expect, test } from '@playwright/test';

test('app shell loads and displays engine version', async ({ page, request }) => {
  const consoleErrors: string[] = [];
  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      consoleErrors.push(msg.text());
    }
  });

  const failedRequests: string[] = [];
  page.on('requestfailed', (req) => {
    failedRequests.push(`${req.method()} ${req.url()} - ${req.failure()?.errorText ?? 'unknown'}`);
  });

  const versionRes = await request.get('/api/version');
  expect(versionRes.ok()).toBeTruthy();
  const versionData = (await versionRes.json()) as { engineVersion: string };
  const expectedVersion = versionData.engineVersion;

  await page.goto('/');

  await expect(page.locator('.top-bar .brand')).toHaveText('MTGSim');
  await expect(page.getByRole('link', { name: 'Table' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Decks' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Start a New Game' })).toBeVisible();

  const footer = page.locator('footer.footer');
  await expect(footer).toBeVisible();
  await expect(footer).toContainText(`Engine ${expectedVersion}`);

  expect(consoleErrors).toEqual([]);
  expect(failedRequests).toEqual([]);
});
