import { expect, test } from '@playwright/test';
import { passButton, seedDeck, startSandboxGame, switchPov, syncCards } from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'priority-and-turns';
const DECK = 'Verify Priority Deck';
const COMBO_DECK = 'Verify Combo Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '20 Synthetic Plains\n20 Synthetic Bear');
  await seedDeck(request, COMBO_DECK, '20 Synthetic Mirror Mage\n20 Synthetic Restorer');
});

test('the pass control: auto pass, full control, and the turn bar', async ({ page }) => {
  const { me } = await startSandboxGame(page, [DECK, DECK]);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await switchPov(page, me.toString());
  const control = page.locator('div.pass').first();
  const mode = page.locator('.pass-mode');
  await expect(mode).toContainText('Auto pass');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'auto-pass',
    'The pass control with auto pass: who has priority, Pass priority, and the mode.',
    control,
  );
  await hoverShot(
    page,
    FEATURE,
    'pass-hover',
    'The hover state of Pass priority.',
    passButton(page),
    page.locator('div.pass'),
  );
  await hoverShot(
    page,
    FEATURE,
    'mode-hover',
    'The hover state of the auto pass switch.',
    mode,
    page.locator('div.pass'),
  );

  await mode.click();
  await expect(mode).toHaveAttribute('aria-pressed', 'true');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'full-control',
    'Full control: the seat stops at every priority. Control+Shift toggles it.',
    control,
  );

  const bar = page.locator('.second-bar');
  await shot(
    page,
    FEATURE,
    'turn-bar',
    'The turn bar: the turn, the active seat, the phases and the step now.',
    bar,
  );

  // With full control, each pass moves one step: the bar follows.
  await clip(
    page,
    FEATURE,
    'pass-steps',
    'Each pass moves play one step on, and the turn bar follows.',
    async () => {
      for (let i = 0; i < 3; i++) {
        await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
        await passButton(page).click();
        await page.waitForTimeout(300);
      }
    },
  );
});

test('loop shortcuts: the folded button and the open panel', async ({ page }) => {
  const { me } = await startSandboxGame(page, [COMBO_DECK, COMBO_DECK]);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await switchPov(page, me.toString());
  const trigger = page.getByRole('button', { name: 'Loop shortcuts' });
  await expect(trigger).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'loop-folded',
    'Loop shortcuts, folded into a button by the piles.',
    trigger,
  );
  await trigger.hover();
  const panel = page.locator('.loop-panel');
  await expect(panel).toBeVisible();
  await shot(
    page,
    FEATURE,
    'loop-open',
    'Loop shortcuts open on hover: record an iteration of a loop, then repeat it.',
    panel,
  );
});
