import { expect, test } from '@playwright/test';
import { openHand } from '../e2e/hand';
import {
  CARD,
  clickHandCard,
  life,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'hand-and-zones';
const HAND_DECK = 'Verify Hand Deck';
const FLASHBACK_DECK = 'Verify Flashback Deck';
const ADVENTURE_DECK = 'Verify Adventure Deck';
/** An invented creature that costs three mana, so it cannot be cast without lands. */
const WARDEN = 31;

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, HAND_DECK, '20 Synthetic Warden\n20 Synthetic Forest');
  await seedDeck(request, FLASHBACK_DECK, '20 Synthetic Flare\n20 Synthetic Mountain');
  await seedDeck(
    request,
    ADVENTURE_DECK,
    '20 Synthetic Wanderer // Synthetic Detour\n20 Synthetic Forest',
  );
});

test('the hand: folded, open, a card that cannot be cast, a land played, and the piles', async ({
  page,
}) => {
  const { me } = await startSandboxGame(page, [HAND_DECK, HAND_DECK], {
    needs: [WARDEN, [CARD.forest, 2]],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'hand-folded',
    'The hand folded at the foot of the table: only the top of the cards shows.',
  );

  await openHand(page);
  const hand = page.locator('.hand-wrapper:not(.outside-hand)');
  await shot(
    page,
    FEATURE,
    'hand-open',
    'The hand opens when the pointer comes over it. Playable cards glow.',
    hand,
  );
  const warden = page.locator('.hand .hand-card[aria-label^="Synthetic Warden"]').first();
  await hoverShot(
    page,
    FEATURE,
    'hand-card-hover',
    'The hover state of a card in the hand, with its zoom.',
    warden,
    page.locator('.table-screen'),
  );

  // A card that cannot be cast says why.
  await warden.click();
  await expect(page.locator('.table-notice')).toHaveText('Not enough mana');
  await shot(
    page,
    FEATURE,
    'cannot-cast',
    'A click on a card that cannot be cast says why, and nothing is cast.',
  );

  // A land flies from the hand to its lane.
  await openHand(page);
  const forest = page.locator('.hand .hand-card[aria-label^="Synthetic Forest"]').first();
  await clip(
    page,
    FEATURE,
    'land-flies',
    'A land played from the hand flies to its lane.',
    async () => {
      await forest.click();
      await expect(
        page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Forest' }),
      ).toBeVisible();
    },
  );

  // The library and the graveyard. A card in the graveyard shows on its pile.
  await switchPov(page, 'sandbox');
  await moveCard(page, WARDEN, 'hand', 'graveyard', me);
  await takeSeat(page, me);
  const zones = page.locator('.viewer-seat-area .zones');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'piles',
    'The library and the graveyard of a seat, with the top card of the graveyard.',
    zones,
  );
  await hoverShot(
    page,
    FEATURE,
    'graveyard-hover',
    'The hover state of the graveyard: the zoom of its top card.',
    page.locator('.viewer-seat-area .graveyard-zone .pile'),
    page.locator('.table-screen'),
  );
  await page.locator('.viewer-seat-area .graveyard-zone .pile').click();
  const list = page.getByRole('dialog', { name: /graveyard list/i });
  await expect(list).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'graveyard-list', 'A click on the graveyard lists its cards.', list);
  await list.getByRole('button', { name: 'Close graveyard list' }).click();
});

test('the second hand: a spell cast again from the graveyard', async ({ page }) => {
  const { me, opp } = await startSandboxGame(page, [FLASHBACK_DECK, FLASHBACK_DECK], {
    needs: [CARD.flare, [CARD.mountain, 3]],
  });
  await moveCard(page, CARD.mountain, 'hand', 'battlefield', me, '2');
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Flare');
  await page.locator('.other-seats .who.target-legal').click();
  await page.getByRole('button', { name: 'Auto pay' }).click();
  await passOnce(page);
  await expect.poll(() => life(page, opp), { timeout: 10000 }).toBe('18');

  // The spell in the graveyard shows in the second hand, next to the hand.
  const secondHand = page.getByRole('list', { name: 'Cards you can use from other zones' });
  const flare = secondHand.getByRole('button', { name: /^Synthetic Flare, in Graveyard/ });
  await expect(flare).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'second-hand-folded',
    'The second hand, folded: it says which zone each card is in.',
  );
  await openHand(page, 'second');
  await flare.click();
  await expect(page.locator('.table-notice')).toHaveText('Not enough mana');
  await shot(
    page,
    FEATURE,
    'second-hand-blocked',
    'Its flashback costs more than the mana there is, so a click says why.',
  );

  await switchPov(page, 'sandbox');
  await moveCard(page, CARD.mountain, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await expect(flare).toHaveClass(/castable/);
  await openHand(page, 'second');
  await shot(
    page,
    FEATURE,
    'second-hand-castable',
    'With the mana, the card in the second hand glows: it can be cast.',
    page.locator('.outside-hand'),
  );
  await hoverShot(
    page,
    FEATURE,
    'second-hand-hover',
    'The hover state of a card in the second hand.',
    flare,
    page.locator('.table-screen'),
  );
  await flare.click();
  await page.locator('.other-seats .who.target-legal').click();
  await page.getByRole('button', { name: 'Auto pay' }).click();
  const entry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Flare' });
  await expect(entry.locator('.stk-note')).toHaveText('Flashback');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'flashback-on-stack',
    'The spell cast from the graveyard is on the stack with a Flashback note.',
    page.locator('.stack-panel'),
  );
});

test('the second hand: an Adventure creature cast from exile', async ({ page }) => {
  const { me } = await startSandboxGame(page, [ADVENTURE_DECK, ADVENTURE_DECK], {
    needs: [CARD.wanderer],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Wanderer');
  const faces = page.getByRole('dialog', { name: /Choose face/ });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'adventure-choice',
    'An Adventure card asks which half to cast.',
    faces,
  );
  await faces.getByRole('radio', { name: /Synthetic Detour/ }).click();
  await faces.getByRole('button', { name: /Confirm/ }).click();
  await passOnce(page);

  const wanderer = page
    .getByRole('list', { name: 'Cards you can use from other zones' })
    .getByRole('button', { name: /^Synthetic Wanderer.*, in Exile/ });
  await expect(wanderer).toBeVisible({ timeout: 10000 });
  await openHand(page, 'second');
  await shot(
    page,
    FEATURE,
    'adventure-in-exile',
    'The card waits in exile, and the second hand offers its creature.',
    page.locator('.outside-hand'),
  );
});
