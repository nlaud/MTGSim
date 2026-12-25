import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  passUntilRequest,
  seedDeck,
  switchPov,
  syncCards,
  tile,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';
import { castAndResolve, pointerAway, startScene } from './scene';

const FEATURE = 'time-travel';
const DECK = 'Verify Time Travel Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '20 Synthetic Clock\n20 Synthetic Chrono');
});

test('time travel: a click on a permanent adds, removes, or leaves a time counter', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, DECK, { hand: ['clock', 'clock', 'chrono'] });
  await castAndResolve(page, me, 'Synthetic Chrono');
  const chrono = tile(page, 'viewer', 'Synthetic Chrono');
  await expect(chrono.locator('.badge-time')).toContainText('2');

  await clickHandCard(page, 'Synthetic Clock');
  await passUntilRequest(page, 'chooseTimeTravel');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'time-travel-pick',
    'Time travel: the permanent with time counters glows, and nothing changes by default.',
  );
  await hoverShot(
    page,
    FEATURE,
    'time-travel-pick-hover',
    'Hover on a permanent that time travel can change.',
    chrono,
  );
  const picked = chrono.locator('.badge-picked');
  await clip(
    page,
    FEATURE,
    'time-travel-cycle',
    'Clicks on the permanent cycle through add, remove, and no change.',
    async () => {
      for (const text of ['+1 time', '-1 time']) {
        await chrono.click();
        await expect(picked).toHaveText(text);
        await page.waitForTimeout(500);
      }
      await chrono.click();
      await expect(picked).toHaveCount(0);
    },
    600,
    chrono,
  );
  await chrono.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'time-travel-add', 'One click: the permanent gets a time counter.');
  await chrono.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'time-travel-remove', 'Two clicks: it loses a time counter.');
  const confirm = page.getByRole('button', { name: /^Confirm/ });
  await hoverShot(page, FEATURE, 'time-travel-confirm-hover', 'Hover on Confirm.', confirm);
  await confirm.click();
  await expect(chrono.locator('.badge-time')).toContainText('1');
});

test('time travel: a pile of identical permanents is split in a dialog', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, DECK, { hand: ['clock', 'chrono', 'chrono', 'chrono'] });
  for (let i = 0; i < 3; i++) await castAndResolve(page, me, 'Synthetic Chrono');
  await clickHandCard(page, 'Synthetic Clock');
  await passUntilRequest(page, 'chooseTimeTravel');
  await tile(page, 'viewer', 'Synthetic Chrono').click();
  const dialog = page.getByRole('dialog', { name: /Time travel/ });
  await dialog.getByLabel('Add a time counter to', { exact: true }).fill('2');
  await dialog.getByLabel('Remove a time counter from', { exact: true }).fill('1');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'time-travel-pile',
    'A pile asks how many copies get a time counter and how many lose one.',
  );
  await hoverShot(
    page,
    FEATURE,
    'time-travel-pile-rest-hover',
    'Hover on Rest, which fills in the copies that are left.',
    dialog.getByRole('button', { name: /Add a time counter to the rest/ }),
    dialog,
  );
  await dialog.getByRole('button', { name: 'Choose' }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'time-travel-pile-picked', 'The pile shows both changes.');
  await page.getByRole('button', { name: /^Confirm/ }).click();
  await switchPov(page, me.toString());
  await expect(page.locator('.viewer-seat-area .bf-tile .badge-time')).toHaveCount(2);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'time-travel-pile-done',
    'The pile is split by the number of time counters.',
  );
});
