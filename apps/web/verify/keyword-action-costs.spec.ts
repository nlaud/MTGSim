import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  life,
  passUntilRequest,
  seedDeck,
  switchPov,
  syncCards,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-action-costs';
const EVIDENCE_DECK = 'Verify Evidence Deck';
const WATERBEND_DECK = 'Verify Waterbend Deck';
const FORAGE_DECK = 'Verify Forage Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, EVIDENCE_DECK, '20 Synthetic Evidence\n20 Synthetic Brute');
  await seedDeck(
    request,
    WATERBEND_DECK,
    '20 Synthetic Tide\n10 Synthetic Squire\n10 Synthetic Pie',
  );
  await seedDeck(request, FORAGE_DECK, '20 Synthetic Gather\n20 Synthetic Pie');
});

test('collect evidence shows the running mana value and gates the confirm button', async ({
  page,
}) => {
  test.setTimeout(120_000);
  await startScene(page, EVIDENCE_DECK, { graveyard: ['brute', 'brute'], hand: ['evidence'] });

  await clickHandCard(page, 'Synthetic Evidence');
  await passUntilRequest(page, 'payUnless');
  const ask = page.getByRole('dialog', { name: /Synthetic Evidence/ });
  await pointerAway(page);
  await shot(page, FEATURE, 'collect-evidence-ask', 'The spell asks whether to pay its cost.');
  const pay = ask.getByRole('button', { name: /^Collect evidence/ });
  await hoverShot(page, FEATURE, 'collect-evidence-ask-hover', 'Hover on Pay.', pay, ask);
  await pay.click();
  await passUntilRequest(page, 'chooseGraveyardCards');

  const dialog = page.getByRole('dialog', { name: /Exile cards from your graveyard/ });
  await expect(dialog.getByRole('status')).toContainText('Mana value: 0 / 4+');
  const confirm = dialog.getByRole('button', { name: /^Exile/ });
  await expect(confirm).toBeDisabled();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'collect-evidence-empty',
    'Collect evidence starts at 0 of 4 with the confirm button disabled.',
  );
  const card = dialog.getByRole('checkbox', { name: /Synthetic Brute/ }).first();
  await hoverShot(
    page,
    FEATURE,
    'collect-evidence-card-hover',
    'Hover on a card that can be evidence.',
    card,
    dialog,
  );
  await card.click();
  await expect(dialog.getByRole('status')).toContainText('Mana value: 4 / 4+');
  await expect(confirm).toBeEnabled();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'collect-evidence-ready',
    'One card with mana value 4 is enough and enables the confirm button.',
  );
  await confirm.click();
  await expect(dialog).toBeHidden();
});

test('waterbend: untapped artifacts and creatures are tapped on the table', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, WATERBEND_DECK, {
    battlefield: ['squire', 'pie'],
    hand: ['tide'],
  });

  await clickHandCard(page, 'Synthetic Tide');
  await passUntilRequest(page, 'payUnless');
  await page.getByRole('button', { name: /^Waterbend/ }).click();
  await passUntilRequest(page, 'chooseWaterbend');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'waterbend-pick',
    'Waterbend 2: the untapped creature and the untapped artifact glow.',
  );
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await tile(page, 'viewer', 'Synthetic Pie').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'waterbend-picked', 'Both are chosen, which pays the whole cost.');
  const confirm = page.getByRole('button', { name: /^Waterbend/ });
  await hoverShot(page, FEATURE, 'waterbend-confirm-hover', 'Hover on Waterbend.', confirm);
  await confirm.click();
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Synthetic Squire')).toHaveClass(/tapped/);
  await pointerAway(page);
  await shot(page, FEATURE, 'waterbend-done', 'The permanents that paid are tapped.');
});

test('forage: exile three cards, or click the Food to sacrifice', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, FORAGE_DECK, {
    battlefield: ['pie'],
    graveyard: ['pie', 'pie', 'pie'],
    hand: ['gather', 'gather'],
  });
  const before = Number(await life(page, me));

  await clickHandCard(page, 'Synthetic Gather');
  await passUntilRequest(page, 'payUnless');
  await page.getByRole('button', { name: /^Forage/ }).click();
  await passUntilRequest(page, 'chooseEffectOption');
  const dialog = page.getByRole('dialog', { name: /Forage/ });
  await expect(dialog).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'forage-choice', 'Forage asks how to pay when both ways are possible.');
  const exile = dialog.getByRole('button', { name: /Exile/ });
  await hoverShot(page, FEATURE, 'forage-choice-hover', 'Hover on one way.', exile, dialog);
  await exile.click();
  await passUntilRequest(page, 'chooseGraveyardCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'forage-exile', 'Three cards are chosen from the graveyard.');
  const cards = page.getByRole('checkbox', { name: /Synthetic Pie/ });
  for (const index of [0, 1, 2]) await cards.nth(index).click();
  await page.getByRole('button', { name: /^Exile/ }).click();
  await expect.poll(async () => Number(await life(page, me))).toBe(before + 1);
  await switchPov(page, me.toString());

  await clickHandCard(page, 'Synthetic Gather');
  await passUntilRequest(page, 'payUnless');
  await page.getByRole('button', { name: /^Forage/ }).click();
  await expect.poll(async () => Number(await life(page, me))).toBe(before + 2);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Synthetic Pie')).toHaveCount(0);
});
