import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  CARD,
  passToOwnMain,
  resolveStack,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'hand-abilities';
const DECK = 'Verify Hand Abilities Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Courier', '40 Synthetic Forest'].join('\n'));
});

test('hand card with an activated ability: badge, hover, dialog, and activation', async ({
  page,
}) => {
  test.setTimeout(60_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [[CARD.courier, 1]],
  });
  await takeSeat(page, me);
  await passToOwnMain(page, me);

  await openHand(page);
  const handCard = page.locator('.hand .hand-card[aria-label^="Synthetic Courier"]').first();
  await expect(handCard).toBeVisible();
  await expect(handCard).toHaveClass(/activatable/);
  await expect(handCard).toContainText('Ability');
  await page.mouse.move(5, 5);
  await openHand(page);
  await shot(
    page,
    FEATURE,
    'hand-ability-badge',
    'A hand card with an activated ability glows and shows the Ability badge.',
  );

  await hoverShot(
    page,
    FEATURE,
    'hand-ability-hover',
    'Hover state and zoom on a hand card with an activated ability.',
    handCard,
  );

  await handCard.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('Discard Synthetic Courier');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'hand-ability-dialog',
    'Clicking the hand card opens the action dialog with its activated ability cost and text.',
    dialog,
  );

  const activateBtn = dialog.getByRole('button', { name: /Draw a card/i });
  await hoverShot(
    page,
    FEATURE,
    'hand-ability-activate-hover',
    'Hover state on the ability button inside the hand card action dialog.',
    activateBtn,
    dialog,
  );

  await activateBtn.click();
  await expect(dialog).toBeHidden();
  await expect
    .poll(() => page.evaluate((s) => window.__currentView?.players[s]?.graveyard.length ?? 0, me))
    .toBe(1);
  await resolveStack(page);
  await expect(page.getByLabel('Game log')).toContainText('activates Synthetic Courier');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'hand-ability-resolved',
    'After activating the hand ability, the card is in the graveyard and a card was drawn.',
  );
});
