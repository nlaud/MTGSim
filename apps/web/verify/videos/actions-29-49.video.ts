import { expect, test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

const elf = token('Plain Elf', 1, 1);
const goat = token('Small Goat', 1, 1);
const ogre = token('Plain Ogre', 3, 3);

film(
  {
    rule: '701.29',
    title: 'Fateseal',
    caption: "Look at the top cards of an opponent's library and put some on the bottom.",
    me: { hand: ['gaze'] },
    opp: { library: ['wyrm', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with fateseal 2', () => t.cast('Gaze'));
    await t.step('The top two cards of Seat 2 show', () => t.until('arrangeLibraryTop'));
    await t.step('Drag the Wyrm to the bottom side', () => t.dragToOtherSide('Wyrm'));
    await t.step('Seat 2 will draw the Forest', () => t.confirm());
  },
);

film(
  {
    rule: '701.30',
    title: 'Clash',
    caption: 'Both players reveal their top card, and the higher mana value wins.',
    me: { hand: ['duel'], library: ['brute'] },
    opp: { library: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a spell that gives 5 life for a won clash', () => t.cast('Duel'));
    await t.step('Both top cards are revealed: 4 beats 0', () => t.until('arrangeLibraryTop'));
    await t.step('Seat 1 keeps its card on top', () => t.confirm());
    await t.step('Seat 2 puts its card on the bottom', async () => {
      await t.until('arrangeLibraryTop');
      await t.choose(/on bottom/);
      await t.confirm();
    });
    await t.step('Seat 1 won the clash and gains 5 life', () => t.see(t.me));
    await t.lives(25, 20);
  },
);

film(
  {
    rule: '701.34',
    title: 'Proliferate',
    caption: 'Pick permanents and players with counters: each gets one more.',
    me: { hand: ['venom', 'harvest'], tokens: [ogre, ogre, ogre] },
    before: async (t) => {
      await t.cast('Venom');
      await t.clickOpponent();
      await t.resolve();
    },
  },
  async (t) => {
    await t.step('Seat 2 has 5 poison counters. The spell puts 9 counters on each Ogre', () =>
      t.cast('Harvest'),
    );
    await t.step('Then it asks what to proliferate', () => t.until('chooseProliferate'));
    await t.step('Pick two of the three Ogres in the pile', async () => {
      await t.my('Plain Ogre').click();
      const many = t.dialog();
      await many.getByRole('textbox').click();
      await many.getByRole('textbox').fill('2');
      await many.getByRole('button', { name: 'Proliferate 2' }).click();
    });
    await t.step('Pick Seat 2 too', () => t.clickOpponent());
    await t.step('Each gets one more counter, and the third Ogre does not', () =>
      t.press(/^Proliferate/),
    );
    await t.shows(t.my('13/13'), 'Plain Ogre');
    await t.shows(t.my('12/12'), 'Plain Ogre');
  },
);

film(
  {
    rule: '701.35',
    title: 'Detain',
    caption: 'The detained creature cannot attack or block until your next turn.',
    me: { hand: ['hold'] },
    opp: { tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that detains a permanent', () => t.cast('Hold'));
    await t.step('Pick the Ogre of Seat 2', () => t.their('Plain Ogre').click());
    await t.step('It has the badge "Detained"', () => t.resolve());
    await expect(t.their('Plain Ogre').locator('.badge-detained')).toBeVisible();
    await t.step('The turn of Seat 2 passes with no attack', () => t.untilStep('endStep', t.opp));
    await t.lives(21, 20);
  },
);

film(
  {
    rule: '701.36',
    title: 'Populate',
    caption: 'Pick a creature token: a copy of it enters.',
    me: { hand: ['bloom'], tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that populates', () => t.cast('Bloom'));
    await t.step('Your creature tokens glow', () => t.until('choosePermanent'));
    await t.step('Pick the Ogre: a copy of it enters', () => t.my('Plain Ogre').click());
    await expect(
      t.page.locator('.viewer-seat-area .bf-tile', { hasText: 'Plain Ogre' }),
    ).toHaveCount(2);
  },
);

film(
  {
    rule: '701.37',
    title: 'Monstrosity',
    caption: 'The creature gets its counters once and becomes monstrous.',
    me: { battlefield: ['colossus'] },
  },
  async (t) => {
    await t.step('The 2/3 has the ability "Monstrosity 3"', () => t.my('Colossus').click());
    await t.step('It gets three +1/+1 counters and is monstrous', () => t.resolve());
    await t.shows(t.my('Colossus'), '5/6');
    await t.step('A second activation does nothing', async () => {
      await t.my('Colossus').click();
      await t.resolve();
    });
    await t.shows(t.my('Colossus'), '5/6');
  },
);

film(
  {
    rule: '701.38',
    title: 'Vote',
    caption: 'Each player votes in turn, and all votes show.',
    me: { hand: ['council'] },
  },
  async (t) => {
    await t.step('Cast a spell that starts a vote', () => t.cast('Council'));
    await t.step('Seat 1 votes first', () => t.until('chooseVote'));
    await t.step('Seat 1 votes for grace', () => t.press('grace'));
    await t.step('Seat 2 sees that vote', () => t.until('chooseVote'));
    await t.step('Seat 2 votes for wrath', () => t.press('wrath'));
    await expect(t.page.getByRole('dialog')).toHaveCount(0);
  },
);

film(
  {
    rule: '701.39',
    title: 'Bolster',
    caption: 'The counters go on your creature with the least toughness.',
    me: { hand: ['bolster'], tokens: [elf, goat, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell with bolster 2', () => t.cast('Bolster'));
    await t.step('Two creatures tie for the least toughness', () => t.until('choosePermanent'));
    await t.step('Pick the Elf: it gets two +1/+1 counters', () => t.my('Plain Elf').click());
    await t.shows(t.my('Plain Elf'), '3/3');
  },
);

film(
  {
    rule: '701.40',
    title: 'Manifest',
    caption: 'The top card of the library enters face down as a 2/2.',
    me: { hand: ['manifest'], library: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that manifests a card', () => t.cast('Manifest'));
    await t.step('A face-down 2/2 enters', () => t.resolve());
    await t.step('It is a creature card: pay its cost {0} to turn it up', () =>
      t.my('Face-down 2/2').click(),
    );
    await t.step('It is the Wyrm, a 3/4');
    await t.shows(t.my('Wyrm'), '3/4');
  },
);

film(
  {
    rule: '701.41',
    title: 'Support',
    caption: 'Up to that many creatures get a +1/+1 counter each.',
    me: { hand: ['rally'], tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell with support 2', () => t.cast('Rally'));
    await t.step('Pick the first creature', () => t.my('Plain Elf').click());
    await t.step('Pick the second creature', () => t.my('Plain Ogre').click());
    await t.step('Each gets a +1/+1 counter', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '2/2');
    await t.shows(t.my('Plain Ogre'), '4/4');
  },
);

film(
  {
    rule: '701.42',
    title: 'Meld',
    caption: 'Two cards are exiled and come back as one permanent.',
    me: { battlefield: ['hound', 'hunter'] },
  },
  async (t) => {
    await t.step('The Hound and the Hunter are a meld pair', () => t.my('Hound').click());
    await t.step('They are exiled and melded into the Chimera', () => t.resolve());
    await t.shows(t.my('Chimera'), '');
    await t.shows(t.my('Hunter'), null);
  },
);

film(
  {
    rule: '701.43',
    title: 'Exert',
    caption: 'Exert an attacker for a bonus: it does not untap in your next untap step.',
    me: { battlefield: ['charger'] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with the Charger', () => t.attack('Charger'));
    await t.step('Click it to exert it', async () => {
      await t.asked('chooseExert');
      await t.my('Charger').click();
    });
    await t.step('Confirm: it is exerted', () => t.press(/^Exert/));
    await expect(t.my('Charger').locator('.badge-exerted')).toBeVisible();
    await t.step('Its ability resolves: Seat 1 gains 4 life', () => t.resolve());
    await t.lives(24, 20);
    await t.step('In the next turn of Seat 1, it stays tapped', () => t.nextTurn('upkeep'));
    await expect(t.my('Charger')).toHaveClass(/tapped/);
  },
);

film(
  {
    rule: '701.44',
    title: 'Explore',
    caption: 'A revealed land goes to the hand. Another card gives a +1/+1 counter.',
    me: { hand: ['wayfinder', 'wayfinder'], library: ['forest', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a creature that explores', () => t.cast('Wayfinder'));
    await t.step('It reveals a land, which goes to the hand', () => t.resolve());
    await t.shows(t.my('Wayfinder'), '1/2');
    await t.step('Cast a second one', () => t.cast('Wayfinder'));
    await t.step('It reveals a nonland card', () => t.until('arrangeLibraryTop'));
    await t.step('Put that card into the graveyard', () => t.choose(/on graveyard/));
    await t.step('The second one gets a +1/+1 counter', () => t.confirm());
    await expect(
      t.page
        .locator('.viewer-seat-area .bf-tile', { hasText: 'Wayfinder' })
        .filter({ hasText: '2/3' }),
    ).toBeVisible();
  },
);

film(
  {
    rule: '701.46',
    title: 'Adapt',
    caption: 'The counters come only when the creature has none.',
    me: { battlefield: ['adapter'] },
  },
  async (t) => {
    await t.step('Click the creature to adapt', () => t.my('Adapter').click());
    await t.step('It gets its +1/+1 counters', () => t.resolve());
    await expect(t.my('Adapter').locator('.badge-plus')).toBeVisible();
    const grown = /\d+\/\d+/.exec(await t.my('Adapter').innerText())?.[0] ?? 'no size';
    await t.step('It has counters now, so a second time does nothing', async () => {
      await t.my('Adapter').click();
      await t.resolve();
    });
    await t.shows(t.my('Adapter'), grown);
  },
);

film(
  {
    rule: '701.47',
    title: 'Amass',
    caption: 'The first time makes an Army. The next time makes it larger.',
    me: { hand: ['muster', 'muster'] },
  },
  async (t) => {
    await t.step('Cast a spell with amass Orcs 2', () => t.cast('Muster'));
    await t.step('An Orc Army with two +1/+1 counters enters', () => t.resolve());
    await t.shows(t.my('Orc Army'), '2/2');
    await t.step('Cast a second one', () => t.cast('Muster'));
    await t.step('The same Army gets two more counters', () => t.resolve());
    await t.shows(t.my('Orc Army'), '4/4');
  },
);

film(
  {
    rule: '701.48',
    title: 'Learn',
    caption: 'Discard a card to draw a card, or take a Lesson from outside the game.',
    me: { hand: ['seminar', 'squire'], deck: '\nSideboard\n1 Synthetic Primer' },
  },
  async (t) => {
    await t.step('Cast a spell with learn', () => t.cast('Seminar'));
    await t.step('It offers to discard a card for a new card', () => t.until('chooseOptional'));
    await t.step('Say no to that', () => t.choose('No'));
    await t.step('Take a Lesson from outside the game', () => t.choose('Yes'));
    await t.step('Cast the Lesson: 2 life', () => t.cast('Primer'));
    await t.step('It resolves', () => t.resolve());
    await t.lives(23, 20);
  },
);

film(
  {
    rule: '701.49',
    title: 'Venture into the dungeon',
    caption: 'Pick a dungeon, then move the marker one room each time.',
    me: { hand: ['delver', 'delver'] },
  },
  async (t) => {
    await t.step('Cast a spell that ventures into the dungeon', () => t.cast('Delver'));
    const pick = t.page.getByRole('dialog', { name: 'Venture into the dungeon' });
    await t.step('Pick one of the dungeons', () => t.passUntilShown(pick));
    await t.step('The Burrow comes in, with the marker on its first room', () =>
      pick.getByRole('button', { name: 'Synthetic Burrow' }).click(),
    );
    await t.step('The first room gives 5 life', () => t.resolve());
    await t.lives(25, 20);
    await t.step('Venture again: the marker moves to the next room', () => t.cast('Delver'));
    await t.step('The last room gives 6 life, and the dungeon is complete', () => t.resolve());
    await t.lives(31, 20);
  },
);

film(
  {
    rule: '701.49',
    title: 'Dungeon rooms',
    caption: 'Where the way forks, the player clicks the next room on the card.',
    me: { hand: ['delver', 'delver'], deck: '\nSideboard\n1 Synthetic Warren' },
    before: async (t) => {
      await t.cast('Delver');
      await t.resolve();
    },
  },
  async (t) => {
    await t.step('The marker is in the first room of the Warren', () =>
      t.page.locator('.viewer-seat-area .dungeon-badge').hover(),
    );
    await t.step('Venture again', () => t.cast('Delver'));
    const card = t.page.locator('.viewer-seat-area .dungeon-card');
    await t.step('Two rooms are open now', () => t.passUntilShown(card));
    await t.step('Pick the right one', () =>
      card.getByRole('button', { name: /^Synthetic Right Wing/ }).click(),
    );
    await t.step('Its ability gives 3 life', () => t.resolve());
    await t.lives(24, 20);
  },
);
