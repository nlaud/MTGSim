import type { APIRequestContext, Locator, Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { addDeck, deckTiles, openMore } from '../e2e/start_form';
import { seedDeck, syncCards } from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'start-flows';
const SIZES = [
  { name: '1600', width: 1600, height: 900 },
  { name: '1024', width: 1024, height: 768 },
];

interface FlowDeck {
  name: string;
  format: string;
  face: string;
}

const FACES = [
  'Synthetic Bear',
  'Synthetic Trampler',
  'Synthetic Beast',
  'Synthetic Blade',
  'Synthetic Charm',
  'Synthetic Crown',
  'Synthetic Dawn',
  'Synthetic Fire',
];
const NAMES = [
  'Ember Rush',
  'Tidebound',
  'Stone Wall',
  'Night Market',
  'Verdant Pact',
  'Iron Parade',
  'Glass Cannon',
  'Moon Garden',
  'Quiet Storm',
  'Red Tide',
  'Silver Lining',
  'Thorn Wall',
  'Hollow Crown',
  'Brass Engine',
  'Pale Harvest',
  'A Very Long Deck Name That Wraps To Two Lines',
];
const FORMATS = ['standard', 'modern', 'commander', 'freeform'];
const DECKS: FlowDeck[] = NAMES.map((name, i) => ({
  name,
  format: FORMATS[i % FORMATS.length] ?? 'freeform',
  face: FACES[i % FACES.length] ?? 'Synthetic Bear',
}));
const NO_FACE = 'Unknown Face';
const SLUGS = new Set([...DECKS.map((d) => slugOf(d.name)), slugOf(NO_FACE)]);

function slugOf(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]+/g, '-');
}

async function seed(request: APIRequestContext, deck: FlowDeck) {
  const response = await request.post('/api/decks', {
    data: {
      name: deck.name,
      format: deck.format,
      text: `1 ${deck.face}\n20 Synthetic Plains\n20 Synthetic Bear`,
    },
  });
  expect([200, 201, 409], `deck "${deck.name}"`).toContain(response.status());
}

test.beforeAll(async ({ request }) => {
  test.setTimeout(120_000);
  await syncCards(request);
  for (const deck of DECKS) await seed(request, deck);
  await seedDeck(request, NO_FACE, '1 Synthetic Name That No Card Has\n20 Synthetic Plains');
});

async function onlyTheseDecks(page: Page, decks: unknown[] | null = null) {
  await page.route('**/api/decks', async (route) => {
    if (route.request().method() !== 'GET') return route.fallback();
    if (decks) return route.fulfill({ json: decks });
    const response = await route.fetch();
    const all = (await response.json()) as { slug: string }[];
    return route.fulfill({ response, json: all.filter((d) => SLUGS.has(d.slug)) });
  });
}

async function faceImagesLoaded(scope: Locator, count: number) {
  await expect(scope.locator('img.card-img.loaded')).toHaveCount(count, { timeout: 30_000 });
}

async function atSizes(page: Page, name: string, caption: string, part?: Locator) {
  for (const size of SIZES) {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `${name}-${size.name}`,
      `${caption} At ${size.width.toString()} by ${size.height.toString()}.`,
      part,
    );
  }
  await page.setViewportSize({ width: 1600, height: 900 });
}

test('the new game panel with 2, 3 and 4 decks, and the deck picker', async ({ page }) => {
  test.setTimeout(180_000);
  await onlyTheseDecks(page);
  await page.goto('/');
  const tiles = deckTiles(page);
  await expect(tiles.getByRole('button', { name: /^Change / })).toHaveCount(2);
  await faceImagesLoaded(tiles, 2);
  await expect(page.getByRole('heading')).toHaveCount(0);
  await atSizes(
    page,
    'game-2-decks',
    'The new game panel with two decks, each a face card with its name.',
  );

  const first = tiles.getByRole('button', { name: /^Change / }).first();
  await hoverShot(
    page,
    FEATURE,
    'tile-hover',
    'The hover state of a deck tile: its face card is outlined and the x shows.',
    first,
    tiles,
  );
  await hoverShot(
    page,
    FEATURE,
    'tile-remove-hover',
    'The hover state of the x on a deck tile.',
    tiles.getByRole('button', { name: /^Remove / }).first(),
    tiles,
  );
  await first.focus();
  await page.keyboard.press('Tab');
  await shot(
    page,
    FEATURE,
    'tile-remove-focus',
    'The x of a deck tile shows on keyboard focus.',
    tiles,
  );
  await page.mouse.move(5, 5);
  await hoverShot(
    page,
    FEATURE,
    'add-hover',
    'The hover state of the plus tile.',
    tiles.getByRole('button', { name: 'Add a deck' }),
    tiles,
  );

  await tiles.getByRole('button', { name: 'Add a deck' }).click();
  const picker = page.getByRole('dialog', { name: 'Choose a deck' });
  await expect(picker).toBeVisible();
  await faceImagesLoaded(picker, 12);
  await expect(picker.getByRole('heading', { level: 4 })).toHaveText([
    'Standard',
    'Modern',
    'Commander',
    'Freeform',
  ]);
  await atSizes(
    page,
    'picker',
    'The deck picker: every deck as its face card, under a heading for its format, sorted by name, and it scrolls.',
  );
  await hoverShot(
    page,
    FEATURE,
    'picker-deck-hover',
    'The hover state of a deck in the picker.',
    picker.getByRole('button', { name: 'Tidebound' }),
  );

  await picker.getByRole('button', { name: 'Stone Wall' }).click();
  await expect(picker).toBeHidden();
  await expect(tiles.getByRole('button', { name: /^Change / })).toHaveCount(3);
  await faceImagesLoaded(tiles, 3);
  await atSizes(
    page,
    'game-3-decks',
    'The panel with three decks: the third seat took the deck picked with the plus tile.',
  );

  await addDeck(page, 'Moon Garden');
  await expect(tiles.getByRole('button', { name: 'Add a deck' })).toHaveCount(0);
  await faceImagesLoaded(tiles, 4);
  await atSizes(
    page,
    'game-4-decks',
    'The panel with four decks: the plus tile is gone at the seat limit of four.',
  );

  await tiles.getByRole('button', { name: /^Change Stone Wall/ }).click();
  await expect(picker).toBeVisible();
  await faceImagesLoaded(picker, 12);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'picker-swap',
    'A click on a deck tile opens the picker with that deck marked, to swap it.',
  );
  await page.keyboard.press('Escape');
  await expect(picker).toBeHidden();

  await tiles.getByRole('button', { name: /^Remove Moon Garden/ }).click();
  await tiles.getByRole('button', { name: /^Remove Stone Wall/ }).click();
  await tiles.getByRole('button', { name: /^Remove Brass Engine/ }).click();
  const start = page.getByRole('button', { name: 'Start Game' });
  await expect(start).toBeDisabled();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'game-1-deck',
    'A single deck: Start Game is disabled until a second deck is added.',
  );
  await addDeck(page, 'Tidebound');

  const more = page.getByRole('button', { name: 'More' });
  await hoverShot(page, FEATURE, 'more-hover', 'The hover state of More.', more);
  await more.click();
  await expect(page.getByLabel('Seed')).toBeVisible();
  await page.mouse.move(5, 5);
  await atSizes(page, 'game-more', 'More open: the format and the seed.');
  await hoverShot(page, FEATURE, 'start-hover', 'The hover state of Start Game.', start);
});

test('the deck picker and More move: a GIF of each', async ({ page }) => {
  test.setTimeout(120_000);
  await onlyTheseDecks(page);
  await page.goto('/');
  const tiles = deckTiles(page);
  await faceImagesLoaded(tiles, 2);
  await page.mouse.move(5, 5);
  const picker = page.getByRole('dialog', { name: 'Choose a deck' });
  await clip(
    page,
    FEATURE,
    'picker-flow',
    'The plus tile opens the picker, and a deck picked in it takes the new seat.',
    async () => {
      await tiles.getByRole('button', { name: 'Add a deck' }).click();
      await expect(picker).toBeVisible();
      await faceImagesLoaded(picker, 12);
      await page.waitForTimeout(400);
      await picker.getByRole('button', { name: 'Stone Wall' }).hover();
      await page.waitForTimeout(400);
      await picker.getByRole('button', { name: 'Stone Wall' }).click();
      await expect(picker).toBeHidden();
    },
  );
  await clip(page, FEATURE, 'more-flow', 'More opens and closes.', async () => {
    const more = page.getByRole('button', { name: 'More' });
    await more.click();
    await page.waitForTimeout(500);
    await more.click();
  });
});

test('the new game panel with no saved deck', async ({ page }) => {
  await onlyTheseDecks(page, []);
  await page.goto('/');
  await expect(page.getByText('No saved decks')).toBeVisible();
  await atSizes(page, 'game-empty', 'The panel with no saved deck: a link to the Decks screen.');
  await hoverShot(
    page,
    FEATURE,
    'empty-link-hover',
    'The hover state of the link to create a deck.',
    page.getByRole('link', { name: 'Create one' }),
  );
});

test('the new run flow opens from the plus button, and shares the deck picker', async ({
  page,
}) => {
  test.setTimeout(180_000);
  await onlyTheseDecks(page);
  await page.goto('/replays');
  const add = page.getByRole('button', { name: 'New run' });
  await add.click();
  const panel = page.getByRole('region', { name: 'New run' });
  const tiles = deckTiles(page);
  await expect(tiles.getByRole('button', { name: /^Change / })).toHaveCount(2);
  await faceImagesLoaded(tiles, 2);
  await atSizes(
    page,
    'run-2-decks',
    'The new run flow: the same deck tiles, a bot on each, Games next to Start run.',
  );

  await addDeck(page, 'Stone Wall');
  await faceImagesLoaded(tiles, 3);
  await atSizes(page, 'run-3-decks', 'Three decks in a run: every deck seats at once.');

  await tiles.getByRole('combobox', { name: 'Bot for Stone Wall' }).hover();
  await shot(page, FEATURE, 'run-bot-hover', 'The hover state of the bot of a deck.', tiles);
  await tiles.getByRole('button', { name: 'Add a deck' }).click();
  await faceImagesLoaded(page.getByRole('dialog', { name: 'Choose a deck' }), 12);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'run-picker', 'The deck picker over the new run flow.');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Choose a deck' })).toBeHidden();
  await expect(panel).toBeVisible();

  await openMore(page);
  await panel.getByLabel('Replays').selectOption('sample');
  await page.mouse.move(5, 5);
  await atSizes(
    page,
    'run-more',
    'More open in a run: the name, the seats, the format, the seed and the replays to keep.',
    panel,
  );
  await hoverShot(
    page,
    FEATURE,
    'run-start-hover',
    'The hover state of Start run.',
    panel.getByRole('button', { name: 'Start run' }),
  );
  await panel.getByLabel('Seats').selectOption('4');
  await expect(panel.getByText('3 decks cannot fill 4 seats')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'run-cannot-fill',
    'Seats set above the number of decks: the run cannot start and says why.',
    panel,
  );

  await page.goBack();
  await expect(panel).toBeHidden();
  await expect(add).toBeVisible();
});

test('the new run flow with no saved deck', async ({ page }) => {
  await onlyTheseDecks(page, []);
  await page.goto('/replays');
  await page.getByRole('button', { name: 'New run' }).click();
  await expect(
    page.getByRole('region', { name: 'New run' }).getByText('No saved decks'),
  ).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'run-empty', 'The new run flow with no saved deck.');
});

test('the card data import blurs the page behind it', async ({ page }) => {
  await onlyTheseDecks(page);
  await page.route('**/api/cards/status', (route) =>
    route.fulfill({
      json: {
        state: 'updating',
        cardDataDate: '2026-11-16',
        lastCheckTime: null,
        progress: {
          phase: 'importing',
          bytesDone: 0,
          bytesTotal: null,
          fileIndex: 3,
          fileCount: 3,
          currentFile: null,
        },
        lastError: null,
      },
    }),
  );
  await page.goto('/decks');
  const card = page.getByRole('alertdialog', { name: 'Importing card data' });
  await expect(card).toBeVisible();
  await expect(page.locator('#root')).toHaveAttribute('inert', '');
  await atSizes(
    page,
    'import-overlay',
    'The import: its card in the middle, the page behind it blurred and not clickable.',
  );
  await page
    .getByRole('link', { name: 'Table' })
    .click({ trial: true, timeout: 1000 })
    .then(
      () => {
        throw new Error('The page behind the import can be clicked');
      },
      () => undefined,
    );
});

test('the card data download covers every screen with its progress', async ({ page }) => {
  await page.route('**/api/cards/status', (route) =>
    route.fulfill({
      json: {
        state: 'updating',
        cardDataDate: '2026-11-16',
        lastCheckTime: null,
        progress: {
          phase: 'downloading',
          bytesDone: 32925286,
          bytesTotal: 85144371,
          fileIndex: 2,
          fileCount: 3,
          currentFile: 'default-cards.jsonl.gz',
        },
        lastError: null,
      },
    }),
  );
  await page.goto('/replays');
  await expect(page.getByRole('alertdialog', { name: 'Downloading card data' })).toBeVisible();
  await expect(page.locator('#root')).toHaveAttribute('inert', '');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'download-overlay',
    'The download: the same card over the Replays page, with the download progress.',
  );
});

test('the Decks screen warns about unsupported cards only when a deck has some', async ({
  page,
  request,
}) => {
  await seedDeck(
    request,
    'Unsupported Verify Deck',
    ['4 Synthetic Unsupported Land', '4 Synthetic Not Legal Anywhere', '32 Synthetic Forest'].join(
      '\n',
    ),
  );
  await page.goto('/decks/unsupported-verify-deck');
  const note = page.getByRole('note', { name: 'Unsupported cards notice' });
  await expect(note).toContainText('1 of 3 not implemented, 1 not planned');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'decks-warning',
    'A deck with unsupported cards: the warning note, styled like the circled colors note.',
  );
  await page.setViewportSize({ width: 1024, height: 768 });
  await shot(page, FEATURE, 'decks-warning-1024', 'The warning at 1024 by 768.');
  await page.setViewportSize({ width: 1600, height: 900 });

  await seedDeck(request, 'Supported Verify Deck', '40 Synthetic Plains');
  await page.goto('/decks/supported-verify-deck');
  await expect(page.getByRole('heading', { name: 'Supported Verify Deck' })).toBeVisible();
  await expect(note).toHaveCount(0);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'decks-no-warning',
    'A deck with every card implemented shows no note.',
  );
});
