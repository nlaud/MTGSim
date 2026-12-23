import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import type { KeywordAbility } from '../src/generated/KeywordAbility';
import {
  clickHandCard,
  creature,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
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
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-creatures';
const AMPLIFY_DECK = 'Verify Amplify Deck';
const COUNTERS_DECK = 'Verify Modular Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    AMPLIFY_DECK,
    '15 Synthetic Broodcaller\n15 Synthetic Frenzy\n15 Synthetic Taunter\n15 Synthetic Forest',
  );
  await seedDeck(
    request,
    COUNTERS_DECK,
    [
      '10 Synthetic Prism Golem',
      '10 Synthetic Ronin',
      '10 Synthetic Reed Kami',
      '10 Synthetic Smother',
      '10 Synthetic Forest',
      '10 Synthetic Mountain',
    ].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const token = (name: string, power: number, keywords: Partial<KeywordAbility>[] = []) => ({
  ...creature(name, power),
  abilities: keywords.map((keyword) => ({
    keywordWith: { kind: 'ward' as const, quality: null, value: null, cost: [], ...keyword },
  })),
});

test('amplify reveals cards of the hand as the creature enters', async ({ page }) => {
  await startScene(page, AMPLIFY_DECK, {
    hand: ['broodcaller', 'frenzy', 'frenzy', 'taunter'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Broodcaller');
  await autoPay(page);
  await passUntilRequest(page, 'chooseHandCards');
  await openHand(page);
  await expect(page.locator('.hand .hand-card.pickable').first()).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'amplify',
    'Amplify: the cards that share a creature type can be picked.',
  );
  const beast = page.locator('.hand .hand-card.pickable[aria-label^="Synthetic Frenzy"]').first();
  await hoverShot(page, FEATURE, 'amplify-card-hover', 'Hover on a card to reveal.', beast);
  await beast.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'amplify-picked', 'One card is picked to be revealed.');
  const reveal = page.getByRole('button', { name: /^Reveal/ });
  await hoverShot(page, FEATURE, 'amplify-confirm-hover', 'Hover on the Reveal button.', reveal);
  await reveal.click();
  await expect(tile(page, 'viewer', 'Synthetic Broodcaller')).toContainText('2/2');
  await pointerAway(page);
  await shot(page, FEATURE, 'amplify-done', 'The creature entered with a counter for the card.');
});

test('provoke calls a creature that then has to block', async ({ page }) => {
  const { me, opp } = await startSandboxGame(page, [AMPLIFY_DECK, AMPLIFY_DECK]);
  const make = (seat: number, definition: ReturnType<typeof token>) =>
    sendDecision(page, { action: 'createTokens', seat, definition, qty: '1' }, true);
  await make(me, token('Verify Taunter', 3, [{ kind: 'provoke' }]));
  await make(opp, token('Verify Ogre', 2));
  await make(opp, token('Verify Goat', 1));
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  const taunter = tile(page, 'viewer', 'Verify Taunter');
  await expect(taunter.locator('.kw-icon[data-keyword="provoke"]')).toBeVisible();
  await taunter.click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await expect(status(page)).toHaveText(/Choose target/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'provoke-target',
    'Provoke: the creature to call is a click on the table.',
  );
  await hoverShot(
    page,
    FEATURE,
    'provoke-target-hover',
    'Hover on a creature that can be called.',
    tile(page, 'other', 'Verify Goat'),
  );
  await tile(page, 'other', 'Verify Goat').click();
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'provoke-may', 'The attacker may still leave the creature alone.');
  await page.getByRole('button', { name: /^Yes/ }).click();
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await switchPov(page, opp.toString());
  await waitForRequest(page, 'declareBlockers');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'provoke-block',
    'The defender declares blockers with the called creature.',
  );
  await page.getByRole('button', { name: 'No blockers' }).click();
  await waitForRequest(page, 'declareBlockers');
  await pointerAway(page);
  await shot(page, FEATURE, 'provoke-must-block', 'Leaving the called creature out is refused.');
});

test('modular counts the colors of sunburst and moves its counters', async ({ page }) => {
  const { me } = await startScene(page, COUNTERS_DECK, {
    hand: ['golem', 'smother', 'smother'],
    battlefield: ['forest', 'mountain', 'ronin', 'kami'],
  });
  await sendDecision(
    page,
    {
      action: 'createTokens',
      seat: me,
      definition: { ...creature('Verify Automaton', 1), cardTypes: ['artifact', 'creature'] },
      qty: '1',
    },
    true,
  );
  await clickHandCard(page, 'Synthetic Prism Golem');
  await autoPay(page);
  await resolveWhatWasCast(page);
  const golem = tile(page, 'viewer', 'Synthetic Prism Golem');
  await expect(golem).toContainText('2/2');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'keyword-icons',
    'Bushido, soulshift and modular have an icon, and the golem has two colors of counters.',
  );
  for (const waits of [resolveWhatWasCast, (p: Page) => passUntilRequest(p, 'chooseTargets')]) {
    await clickHandCard(page, 'Synthetic Smother');
    await golem.click();
    await waitForRequest(page, 'priority');
    await waits(page);
  }
  await expect(status(page)).toHaveText(/Choose target/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'modular-target',
    'Modular: the artifact creature is a click on the table.',
  );
});
