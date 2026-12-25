import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  life,
  passUntil,
  resolveWhatWasCast,
  seedDeck,
  syncCards,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-once';
const DECK = 'Verify Exhaust Deck';
const SPEED_DECK = 'Verify Speed Deck';
const LEGEND_DECK = 'Verify Storied Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Tinkerer', '20 Synthetic Titan', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(request, SPEED_DECK, ['30 Synthetic Racer', '30 Synthetic Forest'].join('\n'));
  await seedDeck(request, LEGEND_DECK, ['30 Synthetic Chronicler', '30 Synthetic Cog'].join('\n'));
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

test('exhaust and power-up can be used only once', async ({ page }) => {
  await startScene(page, DECK, {
    battlefield: ['tinkerer', 'titan', 'forest', 'forest', 'forest', 'forest'],
  });
  await pointerAway(page);
  await shot(page, FEATURE, 'once-ready', 'Both creatures glow: their abilities can be used.');
  for (const [name, key, size] of [
    ['Synthetic Tinkerer', 'exhaust', '3/3'],
    ['Synthetic Titan', 'power-up', '4/4'],
  ] as const) {
    const creature = tile(page, 'viewer', name);
    await hoverShot(page, FEATURE, `${key}-hover`, 'Hover on the creature.', creature);
    await creature.click();
    await autoPay(page);
    await pointerAway(page);
    await shot(page, FEATURE, `${key}-stack`, 'The ability on the stack.');
    await resolveWhatWasCast(page);
    await expect(creature).toContainText(size);
    await expect(creature).not.toHaveClass(/can-activate/);
  }
  await pointerAway(page);
  await shot(page, FEATURE, 'once-used', 'Both abilities are used up and the glow is gone.');
});

test('speed rises as an opponent loses life', async ({ page }) => {
  const { opp } = await startScene(page, SPEED_DECK, {
    battlefield: ['racer'],
  });
  await pointerAway(page);
  await expect(page.locator('.seat-tag.speed')).toHaveText('Speed 1');
  await shot(page, FEATURE, 'speed-one', 'The player has speed 1.');
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.turnNumber === 3);
  await tile(page, 'viewer', 'Synthetic Racer').click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await passUntil(page, (view) => view.step === 'combatDamage' && view.stack.length > 0);
  await pointerAway(page);
  await shot(page, FEATURE, 'speed-trigger', 'The trigger that raises the speed.');
  await resolveWhatWasCast(page);
  expect(await life(page, opp)).toContain('18');
  await pointerAway(page);
  const speed = page.locator('.seat-tag.speed');
  await expect(speed).toHaveText('Speed 2');
  await shot(page, FEATURE, 'speed-two', 'The player has speed 2.');
  await hoverShot(page, FEATURE, 'speed-two-hover', 'Hover on the speed.', speed);
});

test('an enduring story begins with three objects', async ({ page }) => {
  await startScene(page, LEGEND_DECK, {
    hand: ['cog'],
    battlefield: ['chronicler', 'cog'],
  });
  const chronicler = tile(page, 'viewer', 'Synthetic Chronicler');
  await expect(chronicler).toContainText('1/1');
  await pointerAway(page);
  await shot(page, FEATURE, 'story-waits', 'Two objects are not enough for the story.');
  await clickHandCard(page, 'Synthetic Cog');
  await resolveWhatWasCast(page);
  const story = page.locator('.seat-tag.enduring-story');
  await expect(story).toBeVisible();
  await expect(chronicler).toContainText('3/3');
  await pointerAway(page);
  await shot(page, FEATURE, 'story', 'The player has an enduring story.');
  await hoverShot(page, FEATURE, 'story-hover', 'Hover on the story.', story);
});
