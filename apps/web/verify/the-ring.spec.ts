import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  passUntilRequest,
  seedDeck,
  switchPov,
  syncCards,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { castAndResolve, pointerAway, startScene } from './scene';

const FEATURE = 'the-ring';
const DECK = 'Verify Ring Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '40 Synthetic Temptation');
});

test('the Ring-bearer is a click on the table, and the emblem lists what is unlocked', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, DECK, {
    creatures: ['Verify Elf', 'Verify Ogre'],
    hand: ['temptation', 'temptation', 'temptation', 'temptation'],
  });
  const elf = tile(page, 'viewer', 'Verify Elf');
  const ogre = tile(page, 'viewer', 'Verify Ogre');
  const emblem = page.locator('.command-emblem').first();

  await clickHandCard(page, 'Synthetic Temptation');
  await passUntilRequest(page, 'choosePermanent');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'ring-bearer-pick',
    'The Ring tempts you: both creatures glow, and the pass panel asks for the Ring-bearer.',
  );
  await hoverShot(
    page,
    FEATURE,
    'ring-bearer-pick-hover',
    'Hover on a creature that can become the Ring-bearer.',
    elf,
  );
  await elf.click();
  await expect(elf.locator('.badge-ring-bearer')).toBeVisible();
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'ring-bearer-chosen',
    'The chosen creature has the Ring-bearer badge, and the emblem shows level 1.',
  );
  await hoverShot(
    page,
    FEATURE,
    'ring-emblem-level-1-hover',
    'Hover on the emblem after one temptation: one ability is unlocked.',
    emblem,
    page.locator('body'),
  );

  await clickHandCard(page, 'Synthetic Temptation');
  await passUntilRequest(page, 'choosePermanent');
  await ogre.click();
  await expect(ogre.locator('.badge-ring-bearer')).toBeVisible();
  await expect(elf.locator('.badge-ring-bearer')).toHaveCount(0);
  await switchPov(page, me.toString());
  for (const level of ['3', '4']) {
    await clickHandCard(page, 'Synthetic Temptation');
    await passUntilRequest(page, 'choosePermanent');
    await ogre.click();
    await switchPov(page, me.toString());
    await expect(emblem).toHaveText(level);
  }
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'ring-bearer-moved',
    'Another creature is the Ring-bearer now, and the emblem shows level 4.',
  );
  await hoverShot(
    page,
    FEATURE,
    'ring-emblem-level-4-hover',
    'Hover on the emblem after four temptations: all four abilities are listed.',
    emblem,
    page.locator('body'),
  );
});

test('with one creature the Ring needs no choice', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, DECK, {
    creatures: ['Verify Elf'],
    hand: ['temptation'],
  });
  await castAndResolve(page, me, 'Synthetic Temptation');
  await expect(tile(page, 'viewer', 'Verify Elf').locator('.badge-ring-bearer')).toBeVisible();
});
