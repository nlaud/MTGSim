import { expect, test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

const elf = token('Plain Elf', 1, 1);
const ogre = token('Plain Ogre', 3, 3);
const attractions = '1 Synthetic Carousel\n1 Synthetic Coaster';

film(
  {
    rule: '701.50',
    title: 'Connive',
    caption: 'Draw a card, then discard one. A nonland card gives a +1/+1 counter.',
    me: { hand: ['rite', 'squire'], library: ['wyrm'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that makes your creature connive', () => t.cast('Rite'));
    await t.step('Draw a card, then discard the Squire', () => t.discard('Squire'));
    await t.step('A nonland card was discarded: a +1/+1 counter', () => t.see(t.me));
    await t.shows(t.my('Plain Ogre'), '4/4');
  },
);

film(
  {
    rule: '701.51',
    title: 'Open an Attraction',
    caption: 'The top card of the Attraction deck enters the battlefield.',
    me: { hand: ['midway'], deck: attractions },
  },
  async (t) => {
    await t.step('Cast a spell that opens an Attraction', () => t.cast('Midway'));
    await t.step('An Attraction enters, with its lit numbers', () => t.resolve());
    await expect(t.page.locator('.viewer-seat-area .bf-tile')).toHaveCount(1);
  },
);

film(
  {
    rule: '701.52',
    title: 'Roll to visit your Attractions',
    caption: 'Each Attraction with the rolled number lit is visited.',
    me: { hand: ['midway', 'midway'], deck: attractions },
    before: async (t) => {
      for (let i = 0; i < 2; i++) {
        await t.cast('Midway');
        await t.resolve();
      }
      await t.nextTurn('draw');
    },
  },
  async (t) => {
    await t.step('Seat 1 has two Attractions with lit numbers', () => t.my('Coaster').hover());
    await t.step('The main phase starts with a roll of the die', () => t.pass());
    const log = t.page.getByLabel('Game log');
    await expect(log).toContainText(/rolls a d6: \d/);
    const rolled = Number(/rolls a d6: (\d)/.exec(await log.innerText())?.[1]);
    const gain = [3, 5].includes(rolled) ? 5 : 2;
    expect([2, 3, 5, 6], 'the video has to show a visit').toContain(rolled);
    await t.step(`A ${rolled.toString()} is lit: the visit gives ${gain.toString()} life`, () =>
      t.resolve(),
    );
    await t.lives(20 + gain, 20);
  },
);

film(
  {
    rule: '701.53',
    title: 'Incubate',
    caption: 'It makes an Incubator with counters, which transforms for {2}.',
    me: { hand: ['clutch'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with incubate 2', () => t.cast('Clutch'));
    await t.step('An Incubator with two +1/+1 counters enters', () => t.resolve());
    await t.step('Click it and pay {2}', async () => {
      await t.my('Incubator').click();
      await t.pay();
    });
    await t.step('It transforms into a Phyrexian creature', () => t.resolve());
    await t.shows(t.my('Phyrexian'), '2/2');
  },
);

film(
  {
    rule: '701.54',
    title: 'The Ring tempts you',
    caption: 'Pick a Ring-bearer. Each time, the Ring gets one more ability.',
    me: { hand: ['temptation', 'temptation'], tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell: the Ring tempts you', () => t.cast('Temptation'));
    await t.step('Pick the Elf as the Ring-bearer', async () => {
      await t.until('choosePermanent');
      await t.my('Plain Elf').click();
    });
    await expect(t.my('Plain Elf').locator('.badge-ring-bearer')).toBeVisible();
    await t.step('Cast a second one', async () => {
      await t.see(t.me);
      await t.cast('Temptation');
    });
    await t.step('Pick the Ogre this time', async () => {
      await t.until('choosePermanent');
      await t.my('Plain Ogre').click();
    });
    await t.step('The emblem lists its two abilities', async () => {
      await t.see(t.me);
      await t.page.locator('.command-emblem').first().hover();
    });
    await expect(t.page.locator('.command-emblem').first()).toHaveText('2');
  },
);

film(
  {
    rule: '701.55',
    title: 'Villainous choice',
    caption: 'The opponent picks which of the two bad things happens.',
    me: { hand: ['scheme'] },
  },
  async (t) => {
    await t.step('Cast a spell with a villainous choice', () => t.cast('Scheme'));
    await t.step('Target Seat 2', () => t.clickOpponent());
    await t.step('Seat 2 reads both options', () => t.until('chooseEffectOption'));
    await t.step('Seat 2 picks to lose 3 life', () => t.choose(/lose/i));
    await t.lives(20, 17);
  },
);

film(
  {
    rule: '701.56',
    title: 'Time travel',
    caption: 'Add or remove a time counter on each permanent that has one.',
    me: { hand: ['chrono', 'clock'] },
    before: async (t) => {
      await t.cast('Chrono');
      await t.resolve();
    },
  },
  async (t) => {
    await t.step('The Chrono has two time counters', () => t.cast('Clock'));
    await t.step('Time travel: the Chrono glows', () => t.until('chooseTimeTravel'));
    await t.step('One click adds a counter', () => t.my('Chrono').click());
    await t.step('A second click removes one instead', () => t.my('Chrono').click());
    await t.step('Confirm: one time counter is left', () => t.press(/^Confirm/));
    await expect(t.my('Chrono').locator('.badge-time')).toContainText('1');
  },
);

film(
  {
    rule: '701.57',
    title: 'Discover',
    caption: 'Exile cards until a cheap nonland card: cast it free or keep it.',
    me: { hand: ['delve'], library: ['forest', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell with discover 3', () => t.cast('Delve'));
    await t.step('It exiles a Forest, then finds the Wyrm', () => t.until('chooseEffectOption'));
    await t.step('Cast it without paying its cost', () => t.choose(/Cast/));
    await t.step('It resolves', () => t.resolve());
    await t.shows(t.my('Wyrm'), '3/4');
  },
);

film(
  {
    rule: '701.58',
    title: 'Cloak',
    caption: 'The top card enters face down as a 2/2 with ward {2}.',
    me: { hand: ['shroud'], library: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that cloaks a card', () => t.cast('Shroud'));
    await t.step('A face-down 2/2 with ward enters', () => t.resolve());
    const hidden = t.my('Face-down 2/2');
    await expect(hidden.locator('.kw-icon[data-keyword="ward"]')).toBeVisible();
    await t.step('Its controller sees the card under it', () => hidden.hover());
    await t.step('Click it to turn it face up for {0}', () => hidden.click());
    await t.shows(t.my('Wyrm'), '3/4');
  },
);

film(
  {
    rule: '701.59',
    title: 'Collect evidence',
    caption: 'Exile cards with a total mana value of 4 or more from the graveyard.',
    me: { hand: ['evidence'], graveyard: ['brute'], library: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that may collect evidence 4', () => t.cast('Evidence'));
    await t.step('It asks whether to collect', () => t.until('payUnless'));
    await t.step('Collect evidence', async () => {
      await t.choose(/^Collect evidence/);
      await t.until('chooseGraveyardCards');
    });
    await t.step('Pick a card with mana value 4', () => t.choose(/Synthetic Brute/));
    await t.step('Exile it: Seat 1 draws a card', async () => {
      await t.press(/^Exile/);
      await t.pointToHand();
    });
    await expect(t.handCard('Wyrm')).toBeVisible();
  },
);

film(
  {
    rule: '701.60',
    title: 'Suspect',
    caption: 'The suspected creature has menace and cannot block.',
    me: { hand: ['suspect'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that suspects a creature', () => t.cast('Suspect'));
    await t.step('Pick the Ogre', () => t.my('Plain Ogre').click());
    await t.step('It has the badge "Suspected"', () => t.resolve());
    await expect(t.my('Plain Ogre').locator('.badge-suspected')).toBeVisible();
    await t.step('It has menace now', () => t.my('Plain Ogre').hover());
  },
);

film(
  {
    rule: '701.61',
    title: 'Forage',
    caption: 'Exile three cards from the graveyard, or sacrifice a Food.',
    me: { hand: ['gather'], battlefield: ['pie'], graveyard: ['pie', 'pie', 'pie'] },
  },
  async (t) => {
    await t.step('Cast a spell that may forage for 1 life', () => t.cast('Gather'));
    await t.step('Forage', async () => {
      await t.until('payUnless');
      await t.press(/^Forage/);
      await t.until('chooseEffectOption');
    });
    await t.step('Exile three cards, and keep the Food', async () => {
      await t.choose(/Exile/);
      await t.until('chooseGraveyardCards');
    });
    await t.step('Pick the three cards', async () => {
      const cards = t.page.getByRole('checkbox', { name: /Synthetic Pie/ });
      for (const index of [0, 1, 2]) await cards.nth(index).click();
    });
    await t.step('Seat 1 gains 1 life', () => t.press(/^Exile/));
    await t.lives(21, 20);
  },
);

film(
  {
    rule: '701.62',
    title: 'Manifest dread',
    caption: 'One of the top two cards enters face down, the other is milled.',
    me: { hand: ['dread'], library: ['wyrm', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell that manifests dread', () => t.cast('Dread'));
    await t.step('The top two cards show', () => t.until('choosePile'));
    await t.step('Pick the Wyrm to be face down', () => t.choose(/Wyrm/));
    await t.step('The Forest is in the graveyard', () => t.see(t.me));
    await expect(t.my('Face-down 2/2')).toBeVisible();
  },
);

film(
  {
    rule: '701.63',
    title: 'Endure',
    caption: 'Put counters on the creature, or create a Spirit of that size.',
    me: { hand: ['stand', 'stand'], tokens: [elf] },
  },
  async (t) => {
    await t.step('Cast a spell: the Elf endures 3', async () => {
      await t.cast('Stand');
      await t.my('Plain Elf').click();
    });
    await t.step('Pick the three +1/+1 counters', async () => {
      await t.until('chooseEffectOption');
      await t.choose(/counter/i);
    });
    await t.shows(t.my('Plain Elf'), '4/4');
    await t.step('Cast a second one', async () => {
      await t.see(t.me);
      await t.cast('Stand');
      await t.my('Plain Elf').click();
    });
    await t.step('Pick the 3/3 Spirit this time', async () => {
      await t.until('chooseEffectOption');
      await t.choose(/Spirit/);
    });
    await t.shows(t.my('Spirit'), '3/3');
  },
);

film(
  {
    rule: '701.64',
    title: 'Harness',
    caption: 'The permanent is harnessed for as long as it stays.',
    me: { hand: ['harness'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that harnesses a permanent', () => t.cast('Harness'));
    await t.step('Pick the Ogre', () => t.my('Plain Ogre').click());
    await t.step('It has the badge "Harnessed"', () => t.resolve());
    await expect(t.my('Plain Ogre').locator('.badge-harnessed')).toBeVisible();
  },
);

film(
  {
    rule: '701.65',
    title: 'Airbend',
    caption: 'The creature is exiled, and its owner can cast it for {2}.',
    me: { hand: ['gust'], battlefield: ['brute', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell that airbends a creature', () => t.cast('Gust'));
    await t.step('Pick the Brute, which costs {4}', () => t.my('Brute').click());
    await t.step('It is in exile, and shows next to the hand', async () => {
      await t.resolve();
      await t.pointToOutside();
    });
    await t.step('Cast it from exile for {2}', async () => {
      await t.castFromOutside('Brute');
      await t.pay();
    });
    await t.step('It is back', () => t.resolve());
    await t.shows(t.my('Brute'), '4/4');
  },
);

film(
  {
    rule: '701.66',
    title: 'Earthbend',
    caption: 'A land becomes a creature with haste and counters.',
    me: { hand: ['quake'], battlefield: ['mountain'] },
  },
  async (t) => {
    await t.step('Cast a spell with earthbend 3', () => t.cast('Quake'));
    await t.step('Pick your Mountain', () => t.my('Mountain').click());
    await t.step('It is a 3/3 creature with haste, and still a land', () => t.resolve());
    await t.shows(t.my('Mountain'), '3/3');
    await t.step('It can attack at once', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Mountain');
    });
    await t.step('Seat 2 loses 3 life', () => t.untilStep('postCombatMain'));
    await t.lives(20, 17);
  },
);

film(
  {
    rule: '701.67',
    title: 'Waterbend',
    caption: 'Tap artifacts and creatures to pay the cost.',
    me: { hand: ['tide'], battlefield: ['pie'], tokens: [ogre], library: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that may waterbend {2}', () => t.cast('Tide'));
    await t.step('Waterbend', async () => {
      await t.until('payUnless');
      await t.press(/^Waterbend/);
      await t.until('chooseWaterbend');
    });
    await t.step('Click a creature and an artifact to tap them', async () => {
      await t.my('Plain Ogre').click();
      await t.my('Pie').click();
    });
    await t.step('Both are tapped: Seat 1 draws a card', async () => {
      await t.press(/^Waterbend/);
      await t.see(t.me);
      await t.pointToHand();
    });
    await expect(t.my('Plain Ogre')).toHaveClass(/tapped/);
    await expect(t.handCard('Wyrm')).toBeVisible();
  },
);

film(
  {
    rule: '701.68',
    title: 'Blight',
    caption: 'Put -1/-1 counters on a creature you control.',
    me: { hand: ['rot'], tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell with blight 2', () => t.cast('Rot'));
    await t.step('Your creatures glow', () => t.until('choosePermanent'));
    await t.step('Pick the Ogre: two -1/-1 counters', () => t.my('Plain Ogre').click());
    await t.shows(t.my('Plain Ogre'), '1/1');
  },
);

film(
  {
    rule: '701.69',
    title: 'Heal',
    caption: 'All damage on the creature is removed.',
    me: { hand: ['cinder', 'balm'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Deal 2 damage to the 3/3', async () => {
      await t.cast('Cinder');
      await t.my('Plain Ogre').click();
    });
    await t.step('The Ogre has 2 damage', () => t.resolve());
    await t.step('Cast a spell that heals it', async () => {
      await t.cast('Balm');
      await t.my('Plain Ogre').click();
    });
    await t.step('The damage is gone', () => t.resolve());
    await t.shows(t.my('Plain Ogre'), '3/3');
  },
);

film(
  {
    rule: '701.70',
    title: 'Recruit',
    caption: 'Draw, then discard: a nonland card brings a Soldier.',
    me: { hand: ['enlist', 'squire'], library: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that recruits', () => t.cast('Enlist'));
    await t.step('Draw a card, then discard the Squire', () => t.discard('Squire'));
    await t.step('A nonland card was discarded: a Soldier enters', () => t.see(t.me));
    await expect(t.my('Soldier')).toBeVisible();
  },
);

film(
  {
    rule: '701.71',
    title: 'Empower Jace',
    caption: 'The first time makes a Jace. The next time adds loyalty.',
    me: { hand: ['plan', 'plan'] },
  },
  async (t) => {
    await t.step('Cast a spell with empower Jace 3', () => t.cast('Plan'));
    await t.step('A Jace token with loyalty 3 enters', () => t.resolve());
    await t.shows(t.my('Jace'), '3');
    await t.step('Cast a second one', () => t.cast('Plan'));
    await t.step('The same Jace has loyalty 6', () => t.resolve());
    await t.shows(t.my('Jace'), '6');
  },
);

film(
  {
    rule: '701.72',
    title: 'Assimilate',
    caption: 'The creature comes to your side as a Borg.',
    // A free creature in the first hand keeps the game in the main phase until the board is ready.
    me: { hand: ['absorb'], deck: '20 Synthetic Pie' },
    opp: { battlefield: ['squire'] },
  },
  async (t) => {
    await t.step('Cast a spell that assimilates a creature', () => t.cast('Absorb'));
    await t.step('Pick the Squire of Seat 2', () => t.their('Squire').click());
    await t.step('Seat 1 controls it now', () => t.resolve());
    await t.step('Hover shows that it is a Borg', () => t.my('Squire').hover());
    await t.shows(t.their('Squire'), null);
  },
);
