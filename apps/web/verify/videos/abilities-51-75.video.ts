import { test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

film(
  {
    rule: '702.51',
    title: 'Convoke',
    caption: 'Tap creatures to pay for the spell.',
    me: {
      hand: ['march'],
      battlefield: ['forest'],
      tokens: [token('Green Elf', 1, 1, [], { colors: ['green'] }), token('Plain Goat', 1, 1)],
    },
  },
  async (t) => {
    await t.step('Cast a {2}{G} spell with convoke, with one land', () => t.cast('March'));
    await t.step('Tap the Goat for {1}', () => t.my('Plain Goat').click());
    await t.step('Tap the green Elf', () => t.my('Green Elf').click());
    await t.step('The land pays the rest', () => t.pay());
    await t.step('The spell resolves: 4 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.52',
    title: 'Dredge',
    caption: 'Mill cards instead of a draw to return the card to the hand.',
    me: { hand: ['study'], graveyard: ['burrower'], library: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell that draws a card', () => t.cast('Study'));
    await t.step('A card with dredge 2 is in the graveyard: it can replace the draw', () =>
      t.until('chooseGraveyardCards'),
    );
    await t.step('Pick it', () => t.choose(/Synthetic Burrower/));
    await t.step('Two cards are milled, and it returns to the hand', async () => {
      await t.choose(/^Dredge/);
      await t.pointToHand();
    });
  },
);

film(
  {
    rule: '702.53',
    title: 'Transmute',
    caption: 'Discard the card to find one with the same mana value.',
    me: { hand: ['cipherer'], battlefield: ['forest'], rest: ['burrower'] },
  },
  async (t) => {
    await t.step('Click the card with transmute {G}', () => t.cast('Cipherer'));
    await t.step('Choose transmute and pay', async () => {
      await t.choose(/Transmute/);
      await t.pay();
    });
    await t.step('The library opens with the cards of mana value 2', () =>
      t.until('chooseLibraryCards'),
    );
    await t.step('Pick the Burrower', async () => {
      await t.choose(/Synthetic Burrower/);
      await t.confirm();
    });
    await t.step('It is in the hand', () => t.pointToHand());
  },
);

film(
  {
    rule: '702.54',
    title: 'Bloodthirst',
    caption: 'It enters with counters when an opponent was dealt damage this turn.',
    me: { hand: ['zap', 'bloodling'] },
  },
  async (t) => {
    await t.step('Deal 2 damage to Seat 2 first', async () => {
      await t.cast('Zap');
      await t.clickOpponent();
      await t.resolve();
    });
    await t.step('Cast a 1/1 with bloodthirst 2', () => t.cast('Bloodling'));
    await t.step('It enters with two +1/+1 counters', () => t.resolve());
  },
);

film(
  {
    rule: '702.55',
    title: 'Haunt',
    caption: 'The dead card haunts a creature, and works again when that dies.',
    me: { hand: ['quell', 'quell'], battlefield: ['revenant'] },
    opp: { tokens: [token('Plain Goat', 1, 1), token('Plain Ogre', 3, 3)] },
  },
  async (t) => {
    await t.step('Destroy the Revenant with haunt', async () => {
      await t.cast('Quell');
      await t.my('Revenant').click();
    });
    await t.step('Haunt triggers: pick the creature to haunt', async () => {
      await t.until('chooseTargets');
      await t.their('Plain Goat').click();
    });
    await t.step('The Goat is haunted', () => t.resolve());
    await t.step('Destroy the Goat', async () => {
      await t.cast('Quell');
      await t.their('Plain Goat').click();
    });
    await t.step('The haunting card gives 2 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.56',
    title: 'Replicate',
    caption: 'Pay the replicate cost again and again for copies.',
    me: { hand: ['refrains'], battlefield: ['mountain', 'mountain', 'mountain'] },
  },
  async (t) => {
    await t.step('Cast a spell with replicate {R}', () => t.cast('Refrains'));
    await t.step('Pay replicate two times', async () => {
      await t.press(/^More/);
      await t.press(/^More/);
      await t.press('Cast and pay');
    });
    await t.step('Target Seat 2', async () => {
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Replicate makes two copies, each with its own target', async () => {
      await t.until('chooseTargets');
      await t.clickOpponent();
      await t.asked('chooseTargets');
      await t.clickOpponent();
    });
    await t.step('The three spells deal 3 damage', () => t.resolve());
  },
);

film(
  {
    rule: '702.57',
    title: 'Forecast',
    caption: 'Reveal the card in your upkeep to use its ability.',
    me: { hand: ['portent'], battlefield: ['mountain'] },
    before: (t) => t.nextTurn('upkeep'),
  },
  async (t) => {
    await t.step('It is the upkeep of Seat 1. Click the card with forecast', () =>
      t.cast('Portent'),
    );
    await t.step('Use forecast for {R}', async () => {
      await t.dialog().locator('.ability-list button').last().click();
      await t.pay();
    });
    await t.step('It gives 1 life, and the card stays in the hand', async () => {
      await t.resolve();
      await t.pointToHand();
    });
  },
);

film(
  {
    rule: '702.58',
    title: 'Graft',
    caption: 'It gives one of its counters to a creature that enters.',
    me: { hand: ['sprout', 'mimic'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a 0/0 with graft 2', async () => {
      await t.cast('Sprout');
      await t.pay();
    });
    await t.step('It enters with two +1/+1 counters', () => t.resolve());
    await t.step('Cast another creature', async () => {
      await t.cast('Mimic');
      await t.pay();
    });
    await t.step('Graft asks to move a counter', () => t.until('chooseOptional'));
    await t.step('Both creatures have one counter now', () => t.press(/^Yes/));
  },
);

film(
  {
    rule: '702.59',
    title: 'Recover',
    caption: 'When a creature dies, pay to return the card from the graveyard.',
    me: {
      hand: ['quell'],
      battlefield: ['mountain'],
      graveyard: ['salve'],
      tokens: [token('Plain Goat', 1, 1)],
    },
  },
  async (t) => {
    await t.step('A card with recover {R} is in the graveyard. A creature dies', async () => {
      await t.cast('Quell');
      await t.my('Plain Goat').click();
    });
    await t.step('Recover triggers and asks for its cost', () => t.until('payUnless'));
    await t.step('Pay {R}', async () => {
      await t.choose(/^Pay/);
      if (await t.page.getByRole('button', { name: 'Auto pay' }).isVisible()) await t.pay();
    });
    await t.step('The card is back in the hand', () => t.pointToHand());
  },
);

film(
  {
    rule: '702.60',
    title: 'Ripple',
    caption: 'Reveal the top four cards and cast those with the same name.',
    me: {
      hand: ['wavelet'],
      battlefield: ['mountain'],
      library: ['wavelet', 'mountain', 'mountain', 'mountain'],
    },
  },
  async (t) => {
    await t.step('Cast a spell with ripple 4', async () => {
      await t.cast('Wavelet');
      await t.pay();
    });
    await t.step('Ripple triggers', () => t.until('chooseOptional'));
    await t.step('Reveal the top four cards', () => t.press(/^Yes/));
    await t.step('One has the same name: cast it for nothing', () => t.press(/^(Yes|Cast)/));
    await t.step('Its own ripple triggers too. Skip it', async () => {
      await t.until('chooseOptional');
      await t.press(/^No/);
    });
    await t.step('Both spells resolve: 2 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.61',
    title: 'Split second',
    caption: 'No spells or abilities can answer it.',
    me: { hand: ['hush'], battlefield: ['mountain'] },
    opp: { hand: ['zap'] },
    before: async (t) => {
      await t.takeFullControl(t.opp);
    },
  },
  async (t) => {
    await t.step('Cast a spell with split second', async () => {
      await t.cast('Hush');
      await t.pay();
    });
    await t.step('Seat 1 passes, and Seat 2 wants to answer', async () => {
      await t.pass();
      await t.see(t.opp);
    });
    await t.step('A click on the instant says why it cannot be cast', () => t.pickInHand('Zap'));
    await t.step('Seat 2 passes, and the spell resolves', () => t.pass());
  },
);

film(
  {
    rule: '702.62',
    title: 'Suspend',
    caption: 'Pay less, wait for the time counters, and cast it for free.',
    me: { hand: ['omen'], battlefield: ['mountain'] },
  },
  async (t) => {
    await t.step('Click a {5}{R} card with suspend 3', () => t.cast('Omen'));
    await t.step('Suspend it for {R}', async () => {
      await t.choose(/Suspend/);
      const auto = t.page.getByRole('button', { name: 'Auto pay' });
      if (await auto.isVisible()) await t.pay();
    });
    await t.step('It waits in exile with three time counters', () => t.pointToOutside());
    await t.step('Each upkeep of Seat 1 removes one counter', () => t.nextTurn('draw'));
    await t.step('One counter is left after the next one', () => t.nextTurn('draw'));
    await t.step('The last counter is removed: cast the card for free', async () => {
      await t.nextTurn('upkeep');
      await t.until('chooseOptional');
      await t.press(/^(Yes|Cast)/);
    });
    await t.step('It resolves: 8 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.63',
    title: 'Vanishing',
    caption: 'It loses a time counter each upkeep, and dies with the last one.',
    me: { hand: ['mayfly'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a 3/3 with vanishing 3', async () => {
      await t.cast('Mayfly');
      await t.pay();
    });
    await t.step('It enters with three time counters', () => t.resolve());
    await t.step('Upkeep: two counters are left', () => t.nextTurn('draw'));
    await t.step('Upkeep: one counter is left', () => t.nextTurn('draw'));
    await t.step('Upkeep: the last counter goes, and it is sacrificed', () => t.nextTurn('draw'));
  },
);

film(
  {
    rule: '702.65',
    title: 'Aura swap',
    caption: 'Swap the Aura for another one of the hand.',
    me: {
      hand: ['mantle', 'cloak'],
      battlefield: ['mountain', 'mountain'],
      tokens: [token('Plain Elf', 2, 3)],
    },
  },
  async (t) => {
    await t.step('Cast an Aura with aura swap {R}', async () => {
      await t.cast('Mantle');
      await t.my('Plain Elf').click();
      await t.pay();
    });
    await t.step('The Elf gets +1/+4', () => t.resolve());
    await t.step('Click the Aura to use aura swap', async () => {
      await t.page.locator('.bf-attach', { hasText: 'Mantle' }).first().click();
      await t.pay();
    });
    await t.step('Pick the 5-mana Aura of the hand', async () => {
      await t.until('chooseHandCards');
      await t.pickInHand('Cloak');
      await t.press(/^Swap/);
    });
    await t.step('The Cloak is on the Elf: it is a 7/6');
  },
);

film(
  {
    rule: '702.66',
    title: 'Delve',
    caption: 'Exile cards of the graveyard to pay for the spell.',
    me: {
      hand: ['dig'],
      battlefield: ['forest', 'forest'],
      graveyard: ['forest', 'forest', 'forest'],
    },
  },
  async (t) => {
    await t.step('Cast a {4}{G} spell with delve, with two lands', () => t.cast('Dig'));
    await t.step('Exile three cards of the graveyard', async () => {
      const cards = t.dialog().locator('.card-choice');
      for (let i = 0; i < 3; i++) await cards.nth(i).click();
    });
    await t.step('The cost left is {1}{G}', () => t.confirm());
    await t.step('The two lands pay for it', () => t.pay());
    await t.step('The spell resolves: 9 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.67',
    title: 'Fortify',
    caption: 'A Fortification is attached to a land.',
    me: { battlefield: ['mountain', 'palisade'] },
  },
  async (t) => {
    await t.step('Click the Fortification to use fortify {R}', () => t.my('Palisade').click());
    await t.step('Pick the land', async () => {
      await t.my('Mountain').click();
      await t.pay();
    });
    await t.step('The land is fortified and has hexproof', () => t.resolve());
  },
);

film(
  {
    rule: '702.69',
    title: 'Gravestorm',
    caption: 'The spell is copied for each permanent that died this turn.',
    me: {
      hand: ['tally', 'quell'],
      battlefield: ['mountain'],
      tokens: [token('Plain Goat', 1, 1)],
    },
  },
  async (t) => {
    await t.step('A creature dies first', async () => {
      await t.cast('Quell');
      await t.my('Plain Goat').click();
      await t.resolve();
    });
    await t.step('Cast a spell with gravestorm that gives 2 life', async () => {
      await t.cast('Tally');
      await t.pay();
    });
    await t.step('Gravestorm resolves first and makes one copy', () => t.pass());
    await t.step('The copy and the spell give 4 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.71',
    title: 'Transfigure',
    caption: 'Sacrifice it to find a creature with the same mana value.',
    me: { battlefield: ['forest', 'pupa'], rest: ['mimic'] },
  },
  async (t) => {
    await t.step('Click the creature with transfigure {G}', async () => {
      await t.my('Pupa').click();
      await t.pay();
    });
    await t.step('It is sacrificed, and the library opens', () => t.until('chooseLibraryCards'));
    await t.step('Pick a creature with mana value 1', async () => {
      await t.choose(/Synthetic Mimic/);
      await t.confirm();
    });
    await t.step('It enters the battlefield');
  },
);

film(
  {
    rule: '702.72',
    title: 'Champion',
    caption: 'Exile another creature, which returns when this one leaves.',
    me: {
      hand: ['elder', 'quell'],
      battlefield: ['forest', 'forest', 'forest', 'elder'],
    },
    before: async (t) => {
      await t.asked('priority');
    },
  },
  async (t) => {
    await t.step('Cast a 6/6 with "champion a creature"', async () => {
      await t.cast('Elder');
      await t.pay();
    });
    await t.step('Its trigger asks for a creature to exile', () => t.until('payUnless'));
    await t.step('Exile the other Elder', async () => {
      await t.choose(/exile/i);
    });
    await t.step('Destroy the champion', async () => {
      await t.asked('priority');
      await t.cast('Quell');
      await t.my('Elder').click();
    });
    await t.step('The exiled card returns', () => t.settleTriggers());
  },
);

film(
  {
    rule: '702.73',
    title: 'Changeling',
    caption: 'It is every creature type, so it counts for each of them.',
    me: { hand: ['kinship', 'mimic'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('This artifact gives creatures of one type +3/+2', () => t.cast('Kinship'));
    await t.step('As it enters, it asks for the type', () => t.pass());
    await t.step('Choose Goblin', async () => {
      await t
        .dialog()
        .getByRole('textbox')
        .or(t.dialog().getByRole('combobox'))
        .first()
        .fill('Goblin');
      await t.dialog().getByText('Goblin', { exact: true }).first().click();
      if (await t.dialog().isVisible()) await t.confirm();
    });
    await t.step('Cast a 1/1 with changeling', async () => {
      await t.cast('Mimic');
      await t.pay();
    });
    await t.step('It is a Goblin too, so it is a 4/3', () => t.resolve());
  },
);

film(
  {
    rule: '702.74',
    title: 'Evoke',
    caption: 'Cast it for less, and sacrifice it as it enters.',
    me: { hand: ['cinderkin'], battlefield: ['mountain'] },
  },
  async (t) => {
    await t.step('Cast a {4}{R} creature with evoke {R}', () => t.cast('Cinderkin'));
    await t.step('Choose evoke', async () => {
      await t.choose(/Evoke/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters: 3 life, and evoke sacrifices it', () => t.settleTriggers());
  },
);

film(
  {
    rule: '702.75',
    title: 'Hideaway',
    caption: 'Hide one of the top four cards, and play it later for free.',
    me: {
      hand: ['hollow'],
      battlefield: ['forest', 'forest'],
      library: ['gorger', 'forest', 'forest', 'forest'],
    },
  },
  async (t) => {
    await t.step('Cast an artifact with hideaway 4', async () => {
      await t.cast('Hollow');
      await t.pay();
    });
    await t.step('It shows the top four cards', () => t.until('chooseLibraryCards'));
    await t.step('Hide the Gorger', async () => {
      await t.choose(/Synthetic Gorger/);
      await t.confirm();
    });
    await t.step('Use the ability of the artifact', async () => {
      await t.asked('priority');
      await t.my('Hollow').click();
      await t.pay();
    });
    await t.step('Play the hidden card for free', async () => {
      await t.until('chooseOptional');
      await t.press(/^(Yes|Cast|Play)/);
    });
    await t.step('It resolves', () => t.resolve());
  },
);
