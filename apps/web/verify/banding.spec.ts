import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { KeywordId } from '../src/generated/KeywordId';
import {
  creature,
  currentView,
  passUntil,
  passButton,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway } from './scene';

const FEATURE = 'banding';
const DECK = 'Verify Banding Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '40 Synthetic Plains');
});

type Token = [name: string, power: number, qty: string, keywords?: KeywordId[]];

async function boards(page: Page, mine: Token[], theirs: Token[]) {
  const seats = await startSandboxGame(page, [DECK, DECK]);
  const { me, opp } = seats;
  for (const [seat, tokens] of [
    [me, mine],
    [opp, theirs],
  ] as const) {
    for (const [name, power, qty, keywords = []] of tokens) {
      await sendDecision(
        page,
        {
          action: 'createTokens',
          seat,
          definition: creature(name, power, ['haste', ...keywords]),
          qty,
        },
        true,
      );
    }
  }
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  return seats;
}

const chip = (page: Page, text: string) =>
  page.locator('.viewer-seat-area').getByRole('button', { name: text });
const label = (page: Page, name: string) => tile(page, 'viewer', name).locator('.band-chip');
const status = (page: Page) => page.locator('.pass-status');

test('a band forms on the table while attackers are declared', async ({ page }) => {
  const { me, opp } = await boards(
    page,
    [
      ['Verify Captain', 1, '1', ['banding']],
      ['Verify Giant', 5, '1'],
      ['Verify Pack', 2, '3'],
    ],
    [['Verify Ogre', 4, '1']],
  );
  const captain = tile(page, 'viewer', 'Verify Captain');
  const giant = tile(page, 'viewer', 'Verify Giant');
  await expect(captain.locator('.kw-icon[data-keyword="banding"]')).toBeVisible();

  await captain.click();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-offer',
    'An attacker that can attack in a band has a Band button on its tile.',
  );
  await hoverShot(
    page,
    FEATURE,
    'band-offer-hover',
    'Hover on the Band button.',
    chip(page, 'Band: Verify Captain'),
  );
  await chip(page, 'Band: Verify Captain').click();
  await expect(status(page)).toHaveText('Click creatures to add to the band');
  await expect(giant).toHaveClass(/attack-target/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-open',
    'The band is open: only the creatures that can join it are outlined.',
  );
  await hoverShot(page, FEATURE, 'band-join-hover', 'Hover on a creature that can join.', giant);

  await giant.click();
  await expect(label(page, 'Verify Giant')).toHaveText('Band 1');
  await expect(tile(page, 'viewer', 'Verify Pack')).not.toHaveClass(/attack-target/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-full',
    'The giant joined. A second creature without banding cannot, so nothing else is outlined.',
  );

  await hoverShot(
    page,
    FEATURE,
    'band-done-hover',
    'Hover on the Done button, which closes the band.',
    page.getByRole('button', { name: 'Done' }),
  );

  await giant.click();
  await expect(label(page, 'Verify Giant')).toHaveCount(0);
  await tile(page, 'viewer', 'Verify Pack').click();
  await expect(page.locator('.viewer-seat-area .bf-tile', { hasText: 'Verify Pack' })).toHaveCount(
    2,
  );
  await page.keyboard.press('Space');
  await expect(status(page)).toHaveText('Declare attackers');
  await expect(chip(page, 'Band 1: Verify Pack')).toBeVisible();
  await giant.click();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-with-one-of-a-pile',
    'One creature of a pile is in the band, and the rest of the pile stays home.',
  );
  await hoverShot(
    page,
    FEATURE,
    'band-chip-hover',
    'Hover on the button of a band that is formed.',
    chip(page, 'Band 1: Verify Captain'),
  );

  await page.getByRole('button', { name: 'Attack (2)' }).click();
  await expect(captain.locator('.badge-band')).toHaveText('Band 1');
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await switchPov(page, opp.toString());
  await waitForRequest(page, 'declareBlockers');
  await tile(page, 'viewer', 'Verify Ogre').click();
  await tile(page, 'other', 'Verify Captain').click();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-declared',
    'The defender sees which attackers are one band, and blocks one of them.',
  );
  await page.getByRole('button', { name: /^Block \(1\)/ }).click();
  await switchPov(page, me.toString());
  await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-blocked',
    'One blocker blocks the whole band, so no arrow goes to the player.',
  );
  await passButton(page).click();
  await waitForRequest(page, 'assignCombatDamage');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'band-divides',
    'The attacking player divides the damage of the blocker among the band.',
  );
});

test('a pile with banding is a band of its own', async ({ page }) => {
  await boards(page, [['Verify Phalanx', 2, '4', ['banding']]], []);
  await tile(page, 'viewer', 'Verify Phalanx').click();
  await page.getByRole('button', { name: 'Attack with 4' }).click();
  await chip(page, 'Band: Verify Phalanx').click();
  await page.keyboard.press('Escape');
  await expect(chip(page, 'Band 1: Verify Phalanx')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'band-pile', 'Every copy of a pile with banding is in one band.');
  await page.getByRole('button', { name: 'Attack (4)' }).click();
  await expect
    .poll(
      async () =>
        ((await currentView(page))?.battlefield ?? []).filter((g) => g.state.band === 0).length,
    )
    .toBeGreaterThan(0);
});
