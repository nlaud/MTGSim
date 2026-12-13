import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import {
  CARD,
  clickHandCard,
  currentView,
  moveCard,
  passOnce,
  printingOf,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';
import type { GroupView } from '../src/generated/GroupView';

const COPY_DECK = 'Copy Art Deck';
const PILE_DECK = 'Copy Art Pile Deck';

async function tileSources(page: Page, area: string): Promise<string[][]> {
  return page.evaluate(
    (selector) =>
      Array.from(document.querySelectorAll(`${selector} .bf-tile`)).map((tile) =>
        Array.from(tile.querySelectorAll('img')).map((img) => img.getAttribute('src') ?? ''),
      ),
    area,
  );
}

async function tilesWithPrinting(page: Page, area: string, printing: string): Promise<number> {
  const tiles = await tileSources(page, area);
  return tiles.filter((srcs) => srcs.some((src) => src.includes(printing))).length;
}

async function tilesShowing(page: Page, area: string, number: number): Promise<number> {
  return tilesWithPrinting(page, area, printingOf(number));
}

async function tokenCopies(page: Page): Promise<GroupView[]> {
  const view = (await currentView(page)) as { battlefield: GroupView[] };
  return view.battlefield.filter((g) => g.state.kind?.kind === 'token');
}

test.describe('A copy shows the art of what it copies', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      COPY_DECK,
      [
        '10 Synthetic Squire',
        '10 Synthetic Duplicator',
        '10 Synthetic Swift Duplicator',
        '10 Synthetic Clone',
      ].join('\n'),
    );
    await seedDeck(
      request,
      PILE_DECK,
      [
        '10 Synthetic Squire',
        '10 Synthetic Swarm Duplicator',
        '10 Synthetic Goblin Maker',
        '10 Synthetic Duplicator',
      ].join('\n'),
    );
  });

  test('token copies, copies of tokens, and clones of tokens keep the copied art', async ({
    page,
  }) => {
    test.setTimeout(180_000);
    const { me } = await startSandboxGame(page, [COPY_DECK, COPY_DECK], {
      needs: [CARD.squire, CARD.duplicator, CARD.swiftDuplicator, CARD.clone],
    });
    await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    const mine = '.viewer-seat-area';

    await clickHandCard(page, 'Synthetic Duplicator');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
    await page.locator(`${mine} .bf-tile`, { hasText: 'Synthetic Squire' }).first().click();
    await passOnce(page);
    await expect.poll(async () => (await tokenCopies(page)).length).toBe(1);
    await expect.poll(() => tilesShowing(page, mine, CARD.squire)).toBe(2);
    expect(await tilesShowing(page, mine, CARD.duplicator)).toBe(0);
    await takeScreenshot(page, 'copy-art-token-copy.png');

    await switchPov(page, 'sandbox');
    await moveCard(page, CARD.squire, 'battlefield', 'graveyard', me);
    await takeSeat(page, me);
    await expect.poll(() => tilesShowing(page, mine, CARD.squire)).toBe(1);

    await clickHandCard(page, 'Synthetic Swift Duplicator');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
    await page.locator(`${mine} .bf-tile`, { hasText: 'Synthetic Squire' }).first().click();
    await passOnce(page);
    await expect.poll(() => tilesShowing(page, mine, CARD.squire)).toBe(2);
    expect(await tilesShowing(page, mine, CARD.swiftDuplicator)).toBe(0);

    await clickHandCard(page, 'Synthetic Clone');
    await passOnce(page);
    const status = page.locator('.pass-status');
    await expect(status).toHaveText('Choose a permanent for Synthetic Clone to copy');
    await page.locator(`${mine} .bf-tile`, { hasText: 'Synthetic Squire' }).first().click();
    await expect(status).not.toHaveText(/to copy/);
    await expect.poll(() => tilesShowing(page, mine, CARD.squire)).toBe(3);
    expect(await tilesShowing(page, mine, CARD.clone)).toBe(0);
    await expect(page.locator(`${mine} .bf-tile`, { hasText: 'Synthetic Clone' })).toHaveCount(0);

    const copies = page.locator(`${mine} .bf-tile`, { hasText: 'Synthetic Squire' });
    await copies.last().hover();
    await expect(page.locator('img.zoom')).toHaveAttribute(
      'src',
      new RegExp(`/api/images/${printingOf(CARD.squire)}/`),
    );
    const notes = page.locator('.zoom-notes');
    await expect(notes).toContainText('Copy of Synthetic Squire');
    await expect(notes).not.toContainText('+2/+2');
    await copies.last().click({ button: 'right' });
    await page.locator('.zoom-wrap').getByRole('button', { name: 'Why?' }).click();
    const why = page.locator('.why-inspector-dialog');
    await expect(why.locator('.why-art img')).toHaveAttribute(
      'src',
      new RegExp(`/api/images/${printingOf(CARD.squire)}/`),
    );
    await takeScreenshot(page, 'copy-art-why.png');
    await page.keyboard.press('Escape');
    await expect(why).toBeHidden();
    await takeScreenshot(page, 'copy-art-token-of-token.png');

    await switchPov(page, 'sandbox');
    await expect
      .poll(() => tilesShowing(page, '.table-screen', CARD.squire))
      .toBeGreaterThanOrEqual(3);
    expect(await tilesShowing(page, '.table-screen', CARD.clone)).toBe(0);
    const sandboxCopies = page.locator('.table-screen .bf-tile', { hasText: 'Synthetic Squire' });
    await expect(sandboxCopies.locator('.pt')).toHaveText(['2/2', '2/2', '2/2']);
    await expect(page.locator('.table-screen .bf-tile .pt', { hasText: '0/0' })).toHaveCount(0);
    await takeScreenshot(page, 'copy-art-sandbox.png');
  });

  test('a pile of copies and a copy of a token with its own art keep the art', async ({ page }) => {
    test.setTimeout(180_000);
    const { me } = await startSandboxGame(page, [PILE_DECK, PILE_DECK], {
      needs: [CARD.squire, CARD.swarmDuplicator, CARD.goblinMaker, CARD.duplicator],
    });
    await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    const mine = '.viewer-seat-area';

    await clickHandCard(page, 'Synthetic Swarm Duplicator');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
    await page.locator(`${mine} .bf-tile`, { hasText: 'Synthetic Squire' }).first().click();
    await passOnce(page);
    await expect.poll(async () => (await tokenCopies(page)).length).toBe(1);
    expect((await tokenCopies(page))[0]?.qty).toBe('3');
    await expect.poll(() => tilesShowing(page, mine, CARD.squire)).toBe(2);
    expect(await tilesShowing(page, mine, CARD.swarmDuplicator)).toBe(0);
    await takeScreenshot(page, 'copy-art-pile.png');

    await clickHandCard(page, 'Synthetic Goblin Maker');
    await passOnce(page);
    await expect(page.locator(`${mine} .bf-tile`, { hasText: 'Goblin' })).toBeVisible({
      timeout: 10000,
    });
    await expect.poll(() => tilesWithPrinting(page, mine, printingOf(63))).toBe(1);
    await clickHandCard(page, 'Synthetic Duplicator');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
    await page.locator(`${mine} .bf-tile`, { hasText: 'Goblin' }).first().click();
    await passOnce(page);
    await expect.poll(() => tilesWithPrinting(page, mine, printingOf(63))).toBe(2);
    expect(await tilesShowing(page, mine, CARD.duplicator)).toBe(0);
    await takeScreenshot(page, 'copy-art-goblin.png');
  });
});
