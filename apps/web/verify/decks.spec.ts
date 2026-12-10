import { expect, test, type Page } from '@playwright/test';
import { syncCards } from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'decks';
const NAME = 'Verify Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
});

/** The Saved notice that shows after each save. */
const saved = (page: Page) => page.getByRole('status').filter({ hasText: 'Saved' });

test('creating a deck: the editor, the saved deck, and its name', async ({ page }) => {
  await page.goto('/decks');
  const create = page.getByRole('button', { name: 'Create new deck' });
  await expect(create).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'deck-screen', 'The Decks screen: the deck collection on the left.');
  await hoverShot(page, FEATURE, 'create-hover', 'The hover state of Create new deck.', create);

  await create.click();
  const dialog = page.getByRole('dialog', { name: 'Edit decklist' });
  const text = dialog.getByRole('textbox', { name: 'Decklist input' });
  await expect(text).toBeFocused();
  await shot(page, FEATURE, 'editor-new', 'A new deck opens the decklist editor.', dialog);

  await text.fill('4 Synthetic Bear\n20 Synthetic Plains\n1 Synthetic Day');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'editor-typed', 'The editor with a decklist typed in.', dialog);
  const save = dialog.getByRole('button', { name: 'Save' });
  await hoverShot(page, FEATURE, 'save-hover', 'The hover state of Save.', save);
  await save.click();
  await expect(dialog).not.toBeVisible();
  await expect(saved(page)).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'deck-saved', 'The saved deck: its cards in piles and its problems.');

  // The title becomes a text box on a click.
  const title = page.getByRole('button', { name: 'New Deck', exact: true });
  await hoverShot(page, FEATURE, 'title-hover', 'The hover state of the deck name.', title);
  await title.click();
  const nameInput = page.getByRole('textbox', { name: 'Deck name' });
  await expect(nameInput).toBeFocused();
  await nameInput.fill(NAME);
  await shot(page, FEATURE, 'rename', 'A click on the name makes it a text box.', nameInput);
  await nameInput.press('Enter');
  await expect(page.getByRole('heading', { name: NAME })).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Deck collection' })).toContainText(NAME);
});

test('editing a deck: problems, the card viewer, the format, duplicate and delete', async ({
  page,
}) => {
  await page.goto('/decks/verify-deck');
  await expect(page.getByRole('heading', { name: NAME })).toBeVisible();

  const edit = page.getByRole('button', { name: 'Edit decklist' });
  await hoverShot(page, FEATURE, 'edit-hover', 'The hover state of Edit decklist.', edit);
  await edit.click();
  const dialog = page.getByRole('dialog', { name: 'Edit decklist' });
  const text = dialog.getByRole('textbox', { name: 'Decklist input' });
  await text.fill(
    '5 Synthetic Bear\n1 Misspelled Card Name\n1 Synthetic Banned Artifact\n4 Synthetic Plains\n1 Synthetic Day',
  );
  await expect(dialog).toContainText('4 problems', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'editor-problems',
    'The editor counts the problems while typing.',
    dialog,
  );

  // A click outside the editor saves and closes it.
  await page.mouse.click(8, 8);
  await expect(dialog).not.toBeVisible();
  await expect(saved(page)).toBeVisible();
  const problems = page.getByRole('list', { name: 'Deck problems' });
  await expect(problems).toContainText('5 copies of Synthetic Bear. The limit is 4.');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'deck-problems',
    'The problems of the deck, and the flags on its cards.',
  );
  await hoverShot(
    page,
    FEATURE,
    'problem-line-hover',
    'The hover state of a line link in the problems.',
    problems.getByRole('button', { name: 'Edit Line 2 in the decklist' }),
  );

  const bears = page.getByRole('button', { name: '5 copies of Synthetic Bear' });
  await hoverShot(page, FEATURE, 'tile-hover', 'The hover state of a pile of cards.', bears);

  // A click on a card shows it in the viewer. A two-sided card turns over.
  await page.getByRole('button', { name: /Synthetic Day/ }).click();
  const viewer = page.locator('.view');
  await expect(viewer).toContainText('Synthetic Day');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'viewer', 'The card viewer shows the card that was clicked.', viewer);
  const turn = page.getByRole('button', { name: 'Turn over to Synthetic Night' });
  await hoverShot(page, FEATURE, 'turn-over-hover', 'The hover state of Turn over.', turn);
  await turn.click();
  await expect(viewer.locator('.viewer-flipper')).toHaveClass(/flipped/);
  await expect
    .poll(
      () =>
        viewer
          .locator('.viewer-flipper')
          .evaluate((el) => new DOMMatrix(getComputedStyle(el).transform).m11),
      { timeout: 5000 },
    )
    .toBeLessThan(-0.999);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'viewer-turned', 'The viewer after Turn over: the other face.', viewer);

  // Freeform has no copy limit and no ban list.
  await page.getByRole('combobox', { name: 'Format selection' }).selectOption('freeform');
  await expect(saved(page)).toBeVisible();
  await expect(problems).not.toContainText('The limit is 4');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'format-freeform', 'In Freeform, only the unknown card is a problem.');

  const duplicate = page.getByRole('button', { name: 'Duplicate deck' });
  await hoverShot(
    page,
    FEATURE,
    'duplicate-hover',
    'The hover state of Duplicate deck.',
    duplicate,
  );
  await duplicate.click();
  const rail = page.getByRole('navigation', { name: 'Deck collection' });
  await expect(rail).toContainText(`${NAME} copy`);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'duplicated', 'The copy of the deck, open and in the collection.');

  const remove = page.getByRole('button', { name: 'Delete deck' });
  await hoverShot(page, FEATURE, 'delete-hover', 'The hover state of Delete deck.', remove);
  page.once('dialog', (confirm) => void confirm.accept());
  await remove.click();
  await expect(rail).not.toContainText(`${NAME} copy`);
});
