import { expect, test } from '../../e2e/fixtures';
import { sendDecision, takeSeat } from '../../e2e/table_helpers';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

const elf = token('Plain Elf', 1, 1);
const ogre = token('Plain Ogre', 3, 3);

film(
  {
    rule: '115.6',
    title: 'Target for each opponent',
    caption: 'An opponent can be left out.',
    seats: 3,
    me: { hand: ['culling'] },
    opp: { tokens: [elf] },
    before: async (t) => {
      const third = 3 - t.me - t.opp;
      await sendDecision(
        t.page,
        { action: 'createTokens', seat: third, definition: ogre, qty: '1' },
        true,
      );
      await takeSeat(t.page, t.me);
    },
  },
  async (t) => {
    await t.step('Destroy up to one creature of each opponent', () => t.cast('Culling'));
    await t.asked('chooseTargets');
    await t.step('Pick only the Ogre of Seat 3', () => t.their('Plain Ogre').click());
    await t.step('Done leaves Seat 2 out', () => t.press(/^Done/));
    await t.step('Only the Ogre is destroyed', () => t.resolve());
    await t.shows(t.their('Plain Ogre'), null);
    await expect(t.their('Plain Elf')).toBeVisible();
  },
);

film(
  {
    rule: '201.4',
    title: 'Name a card',
    caption: 'The search finds a double-faced card by its front face.',
    me: { hand: ['censor'] },
  },
  async (t) => {
    await t.step('Cast an artifact that names a creature card', () => t.cast('Censor'));
    await t.until('chooseNamed');
    await t.step('Search for the front face', () =>
      t
        .dialog()
        .getByRole('textbox', { name: 'Card name' })
        .pressSequentially('Synthetic Da', { delay: 60 }),
    );
    await t.step('Pick the name', () => t.choose(/^Synthetic Day /));
    await t.step('The artifact shows the chosen name', () => t.my('Censor').hover());
    await t.shows(t.my('Censor').locator('.badge-chosen'), 'Chosen: Synthetic Day');
  },
);

film(
  {
    rule: '601.2h',
    title: 'Pay from a pile',
    caption: 'One click takes one creature of a pile.',
    me: { hand: ['altar'], tokens: [elf, elf, elf, elf, elf], library: ['wyrm', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that costs a creature', () => t.cast('Altar'));
    await t.step('One click on the pile takes one Elf', () => t.my('Plain Elf').click());
    await t.shows(t.my('Plain Elf').locator('.badge-picked'), '1 chosen');
    await t.step('Sacrifice it', () => t.press('Sacrifice'));
    await t.step('Four Elves stay', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '4');
  },
);

film(
  {
    rule: '605.4a',
    title: 'Mana trigger with a color',
    caption: 'The color is asked at once, without the stack.',
    me: { battlefield: ['glowcap', 'forest'] },
  },
  async (t) => {
    await t.step('Each land that you tap adds one more mana of any color', () =>
      t.my('Glowcap').hover(),
    );
    await t.step('Tap the Forest', () => t.my('Forest').click());
    await t.asked('chooseColorChoice');
    await t.step('Pick red', () => t.press(/red/i));
    await t.step('One green and one red mana are in the pool');
  },
);

film(
  {
    rule: '616.1',
    title: 'Order of damage effects',
    caption: 'The player who is hit picks the effect that applies first.',
    me: { tokens: [token('Plain Bear', 2, 2), token('Plain Wolf', 2, 2)] },
    opp: { battlefield: ['gauze', 'bruiser'] },
  },
  async (t) => {
    await t.untilStep('declareAttackers');
    await t.step('Attack with two 2/2 creatures', () => t.attack('Plain Bear', 'Plain Wolf'));
    await t.untilStep('combatDamage');
    await t.asked('chooseReplacement');
    await t.see(t.opp);
    await t.step('Seat 2 has "prevent 1" and "double the damage"', () => t.my('Bruiser').hover());
    await t.step('Prevent 1 first', () => t.my('Gauze').click());
    await t.see(t.me);
    await t.step('Each attacker deals (2 - 1) x 2 damage, 4 in total');
    await t.lives(20, 16);
  },
);
