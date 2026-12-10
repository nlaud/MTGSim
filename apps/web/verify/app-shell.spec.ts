import { expect, test } from '@playwright/test';
import { hoverShot, shot } from './evidence';

const FEATURE = 'app-shell';

/*
 * The first journey of a run: the server starts with no card data, so the notice that asks for
 * it shows. The other journeys download the card data in their beforeAll.
 */
test('the top bar, the footer, and the card data download', async ({ page, request }) => {
  test.setTimeout(90_000);
  const status = (await (await request.get('/api/cards/status')).json()) as { state: string };
  test.skip(status.state === 'ready', 'The card data is there already: run this journey first.');

  await page.goto('/decks');
  const banner = page.getByRole('region', { name: 'Card data required notice' });
  await expect(banner).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'no-card-data',
    'Before the first download: the notice and the footer ask for the card data.',
  );
  const footer = page.locator('footer.footer');
  const download = footer.getByRole('button', { name: 'Download card data' });
  await hoverShot(
    page,
    FEATURE,
    'download-hover',
    'The hover state of Download card data.',
    download,
    footer,
  );
  await download.click();
  await expect(footer).toContainText(/Card data \d{4}-\d{2}-\d{2}/, { timeout: 30000 });
  await expect(banner).not.toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'card-data-ready',
    'After the download: the footer shows the date of the card data.',
    footer,
  );
  await hoverShot(
    page,
    FEATURE,
    'check-updates-hover',
    'The hover state of Check for updates.',
    footer.getByRole('button', { name: 'Check for updates' }),
    footer,
  );

  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  await shot(
    page,
    FEATURE,
    'top-bar',
    'The top bar: the Table, Decks and Replays screens, and the sound switch.',
    page.locator('header').first(),
  );
  await hoverShot(
    page,
    FEATURE,
    'nav-hover',
    'The hover state of a link in the top bar.',
    nav.getByRole('link', { name: 'Replays' }),
    page.locator('header').first(),
  );
  const mute = page.getByRole('button', { name: /mute sounds/i });
  await hoverShot(page, FEATURE, 'mute-hover', 'The hover state of the sound switch.', mute);
  await mute.click();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'muted', 'With the sounds off, the switch shows it.', mute);
});
