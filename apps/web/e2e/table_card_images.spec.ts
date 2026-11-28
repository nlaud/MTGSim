import { expect, test, type Page } from '@playwright/test';
import {
  CARD,
  currentView,
  clickHandCard,
  passOnce,
  moveCard,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';
import type { GroupView } from '../src/generated/GroupView';

const ART_DECK = 'Card Images Deck';

/** The id of a fake Scryfall printing for a card number: 41 gives 41414141-4141-... */
function printingOf(number: number): string {
  const h = number.toString(16).padStart(2, '0');
  return `${h}${h}${h}${h}-${h}${h}-${h}${h}-${h}${h}-${h.repeat(6)}`;
}

/** The printing ids that the table images of a seat point at, by the name on the tile. */
async function tileImages(page: Page): Promise<{ name: string; src: string }[]> {
  return page.evaluate(() =>
    Array.from(document.querySelectorAll('.viewer-seat-area .bf-tile')).flatMap((tile) => {
      const name = tile.textContent;
      return Array.from(tile.querySelectorAll('img')).map((img) => ({
        name: name.trim(),
        src: img.getAttribute('src') ?? '',
      }));
    }),
  );
}

test.describe('Card images show the right card', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      ART_DECK,
      ['14 Synthetic Clone', '13 Synthetic Squire', '13 Synthetic Mirror Mage'].join('\n'),
    );
  });

  test('every tile shows the image of its own card, and a copy shows what it copies', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [ART_DECK, ART_DECK], {
      needs: [CARD.squire, CARD.mirrorMage, [CARD.clone, 2]],
    });
    await moveCard(page, CARD.squire, 'hand', 'battlefield', me, '1');
    await moveCard(page, CARD.mirrorMage, 'hand', 'battlefield', me, '1');
    await takeSeat(page, me);

    // Every image points at the printing of the card on its tile.
    await expect(page.locator('.viewer-seat-area .bf-tile img').first()).toBeAttached();
    const checkOwnArt = async () => {
      const images = await tileImages(page);
      expect(images.length).toBeGreaterThan(0);
      for (const { name, src } of images) {
        const number = name.includes('Squire') ? CARD.squire : CARD.mirrorMage;
        if (name.includes('Squire') || name.includes('Mirror Mage')) {
          expect(src, name).toContain(`/api/images/${printingOf(number)}/`);
        }
      }
    };
    await checkOwnArt();

    // The clone enters as a copy of the squire: its tile shows the squire art.
    await clickHandCard(page, 'Synthetic Clone');
    await passOnce(page);
    // The permanents it may copy glow on the table, and a click on one answers.
    const status = page.locator('.pass-status');
    await expect(status).toHaveText('Choose a permanent for Synthetic Clone to copy');
    await expect(page.getByLabel('Rules text')).toContainText(
      'You may have Synthetic Clone enter as a copy of a creature with power 2 or less.',
    );
    const squire = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Squire' });
    await expect(squire.first()).toHaveClass(/target-legal/);
    await takeScreenshot(page, 'ability-text-copy.png');
    await squire.first().click();
    await expect(status).not.toHaveText(/to copy/);

    const view = (await currentView(page)) as { battlefield: GroupView[] };
    const clone = view.battlefield.find(
      (g) => g.state.kind?.kind === 'card' && g.state.kind.value.endsWith('58'.padStart(12, '0')),
    );
    const art = clone?.state.artSource;
    expect(art?.kind).toBe('card');
    expect(art?.kind === 'card' ? art.value.oracleId.endsWith('53') : false).toBe(true);
    const squireTiles = await page
      .locator('.viewer-seat-area .bf-tile img')
      .evaluateAll((imgs) => imgs.map((img) => img.getAttribute('src') ?? ''));
    const squireArt = squireTiles.filter((src) => src.includes(printingOf(CARD.squire)));
    expect(squireArt.length).toBeGreaterThanOrEqual(2);
    expect(squireTiles.some((src) => src.includes(printingOf(CARD.clone)))).toBe(false);

    // A second clone copies the mage: it shows the mage art, and the first clone keeps the squire.
    await clickHandCard(page, 'Synthetic Clone');
    await passOnce(page);
    await expect(status).toHaveText('Choose a permanent for Synthetic Clone to copy');
    await page
      .locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Mirror Mage' })
      .first()
      .click();
    await expect(status).not.toHaveText(/to copy/);
    const after = (await currentView(page)) as { battlefield: GroupView[] };
    const arts = after.battlefield.flatMap((g) =>
      g.state.kind?.kind === 'card' && g.state.kind.value.endsWith('58') && g.state.artSource
        ? [g.state.artSource.kind === 'card' ? g.state.artSource.value.oracleId.slice(-2) : '']
        : [],
    );
    expect(arts.sort()).toEqual(['53', '55']);
    const sources = await page
      .locator('.viewer-seat-area .bf-tile img')
      .evaluateAll((imgs) => imgs.map((img) => img.getAttribute('src') ?? ''));
    expect(
      sources.filter((src) => src.includes(printingOf(CARD.mirrorMage))).length,
    ).toBeGreaterThanOrEqual(2);
    expect(sources.some((src) => src.includes(printingOf(CARD.clone)))).toBe(false);

    // The Sandbox shows everything, and a copy there shows the copied art too.
    await switchPov(page, 'sandbox');
    const sandboxSources = await page
      .locator('.bf-tile img')
      .evaluateAll((imgs) => imgs.map((img) => img.getAttribute('src') ?? ''));
    expect(sandboxSources.some((src) => src.includes(printingOf(CARD.clone)))).toBe(false);
    expect(
      sandboxSources.filter((src) => src.includes(printingOf(CARD.mirrorMage))).length,
    ).toBeGreaterThanOrEqual(2);
  });
});
