import { test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

film(
  {
    rule: '702.33',
    title: 'Kicker',
    caption: 'Optional extra costs, each with its own effect.',
    me: {
      hand: ['legate'],
      battlefield: ['forest', 'forest', 'forest', 'forest'],
      library: ['forest'],
    },
  },
  async (t) => {
    await t.step('Cast a creature with kicker {1} and kicker {2}', () => t.cast('Legate'));
    await t.step('Pay both kickers', async () => {
      await t.dialog().getByRole('checkbox').first().click();
      await t.dialog().getByRole('checkbox').nth(1).click();
    });
    await t.step('Cast it for {3}{G}', async () => {
      await t.press('Cast and pay');
      await t.pay();
    });
    await t.step('It enters, and a trigger for each kicker follows', () => t.settleTriggers());
    await t.step('Seat 1 gained 2 life and drew a card', () => t.pointToHand());
  },
);

film(
  {
    rule: '702.33',
    title: 'Multikicker',
    caption: 'Multikicker is paid any number of times.',
    me: { hand: ['swarm'], battlefield: ['forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a 1/1 with multikicker {1}', () => t.cast('Swarm'));
    await t.step('Pay it two times', async () => {
      await t.press('More for Multikicker');
      await t.press('More for Multikicker');
    });
    await t.step('Cast it for {2}{G}', async () => {
      await t.press('Cast and pay');
      await t.pay();
    });
    await t.step('It enters with two +1/+1 counters', () => t.resolve());
  },
);

film(
  {
    rule: '702.34',
    title: 'Flashback',
    caption: 'Cast the card from the graveyard for its flashback cost.',
    me: { graveyard: ['flare'], battlefield: ['mountain', 'mountain'] },
  },
  async (t) => {
    await t.step('A card with flashback {1}{R} is in the graveyard: click it', () =>
      t.castFromOutside('Flare'),
    );
    await t.step('Target Seat 2', () => t.clickOpponent());
    await t.step('Pay the flashback cost', () => t.pay());
    await t.step('It deals 2 damage, and then it is exiled', () => t.resolve());
  },
);

film(
  {
    rule: '702.35',
    title: 'Madness',
    caption: 'A discarded card is cast for its madness cost.',
    me: { hand: ['fling', 'frenzy'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a spell that makes you discard a card', () => t.cast('Fling'));
    await t.step('Discard the creature with madness {G}', () => t.discard('Frenzy'));
    await t.step('It is exiled, and its trigger resolves', () => t.until('chooseOptional'));
    await t.step('Cast it for {G} instead of {4}{G}', async () => {
      await t.press('Yes');
      await t.pay();
    });
    await t.step('The 5-mana creature enters', () => t.resolve());
  },
);

film(
  {
    rule: '702.37',
    title: 'Morph',
    caption: 'Cast the card face down as a 2/2, and turn it up later.',
    me: { hand: ['maskling'], battlefield: ['forest', 'forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a 3/3 with morph {1}', () => t.cast('Maskling'));
    await t.step('Choose face down, for {3}', async () => {
      await t.choose(/Face down/);
      await t.confirm();
      await t.pay();
    });
    await t.step('A face-down 2/2 enters', () => t.resolve());
    await t.step('Click it to turn it face up for {1}', async () => {
      await t.page.locator('.viewer-seat-area .bf-tile.face-down').click();
      await t.pay();
    });
    await t.step('It is the 3/3 again');
  },
);

film(
  {
    rule: '702.38',
    title: 'Amplify',
    caption: 'Reveal cards that share a creature type for +1/+1 counters.',
    me: { hand: ['broodcaller', 'frenzy', 'frenzy'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a Beast with amplify 1', async () => {
      await t.cast('Broodcaller');
      await t.pay();
    });
    await t.step('As it enters, it asks for Beast cards of the hand', () =>
      t.until('chooseHandCards'),
    );
    await t.step('Reveal two Beasts', async () => {
      await t.pickInHand('Frenzy');
      await t.pickInHand('Frenzy', 1);
      await t.press(/^Reveal/);
    });
    await t.step('It enters with two +1/+1 counters');
  },
);

film(
  {
    rule: '702.39',
    title: 'Provoke',
    caption: 'The attacker untaps a creature and makes it block.',
    me: { tokens: [token('Loud Goblin', 3, 3, [{ kind: 'provoke' }])] },
    opp: { tokens: [token('Shy Goat', 1, 1), token('Plain Ogre', 2, 2)] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('The 3/3 with provoke attacks', () => t.attack('Loud Goblin'));
    await t.step('Pick the creature that has to block', () => t.their('Shy Goat').click());
    await t.step('The trigger resolves', () => t.until('chooseOptional'));
    await t.step('Provoke it', () => t.press(/^Yes/));
    await t.block('The Goat must block the Goblin', ['Shy Goat', 'Loud Goblin']);
    await t.step('The Goat dies', () => t.pass());
  },
);

film(
  {
    rule: '702.40',
    title: 'Storm',
    caption: 'The spell is copied for each spell cast before it this turn.',
    me: { hand: ['squall', 'lull', 'lull'], battlefield: ['mountain'] },
    opp: { tokens: [token('Plain Ogre', 3, 3)] },
  },
  async (t) => {
    await t.step('Cast two other spells first', async () => {
      for (let i = 0; i < 2; i++) {
        await t.cast('Lull');
        await t.their('Plain Ogre').click();
        await t.resolve();
      }
    });
    await t.step('Cast a spell with storm that deals 1 damage', async () => {
      await t.cast('Squall');
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Storm makes two copies, each with its own target', async () => {
      await t.until('chooseTargets');
      await t.clickOpponent();
      await t.asked('chooseTargets');
      await t.clickOpponent();
    });
    await t.step('The copies and the spell deal 3 damage in total', () => t.resolve());
  },
);

film(
  {
    rule: '702.41',
    title: 'Affinity',
    caption: 'It costs {1} less for each artifact you control.',
    me: { hand: ['hulk'], battlefield: ['blade', 'blade', 'blade', 'forest'] },
  },
  async (t) => {
    await t.step('The Hulk costs {4} and has affinity for artifacts', () => t.pointToHand());
    await t.step('With three artifacts, it costs {1}', () => t.cast('Hulk'));
    await t.step('One land pays for it', () => t.pay());
    await t.step('The 4/4 enters', () => t.resolve());
  },
);

film(
  {
    rule: '702.42',
    title: 'Entwine',
    caption: 'Pay the entwine cost to choose every mode.',
    me: { hand: ['braid'], battlefield: ['mountain', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with two modes and entwine {G}', () => t.cast('Braid'));
    await t.step('Pay entwine', async () => {
      await t.choose(/Entwine/);
      await t.press('Cast and pay');
    });
    await t.step('Target Seat 2 for the first mode', async () => {
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Both modes happen: 2 life lost, 3 life gained', () => t.resolve());
  },
);

film(
  {
    rule: '702.43',
    title: 'Modular',
    caption: 'When it dies, its +1/+1 counters move to an artifact creature.',
    me: {
      hand: ['golem', 'quell'],
      battlefield: ['forest', 'mountain'],
      tokens: [token('Tin Soldier', 1, 1, [], { cardTypes: ['artifact', 'creature'] })],
    },
  },
  async (t) => {
    await t.step('Cast a Golem with modular', async () => {
      await t.cast('Prism Golem');
      await t.pay();
    });
    await t.step('It enters with two +1/+1 counters', () => t.resolve());
    await t.step('Destroy the Golem', async () => {
      await t.cast('Quell');
      await t.my('Prism Golem').click();
    });
    await t.step('Modular triggers: pick the artifact creature', async () => {
      await t.until('chooseTargets');
      await t.my('Tin Soldier').click();
    });
    await t.step('Move the counters', async () => {
      await t.until('chooseOptional');
      await t.press(/^Yes/);
    });
    await t.step('The Soldier is a 3/3');
  },
);

film(
  {
    rule: '702.44',
    title: 'Sunburst',
    caption: 'It enters with a counter for each color of mana spent.',
    me: { hand: ['golem'], battlefield: ['forest', 'mountain'] },
  },
  async (t) => {
    await t.step('Cast a 0/0 with sunburst for {2}', () => t.cast('Prism Golem'));
    await t.step('Pay with green and red mana', () => t.pay());
    await t.step('Two colors: it enters with two +1/+1 counters', () => t.resolve());
  },
);

film(
  {
    rule: '702.46',
    title: 'Soulshift',
    caption: 'When it dies, a Spirit card returns from the graveyard to the hand.',
    me: { hand: ['quell'], battlefield: ['kami'], graveyard: ['revenant'] },
  },
  async (t) => {
    await t.step('Destroy the Kami with soulshift 3', async () => {
      await t.cast('Quell');
      await t.my('Reed Kami').click();
    });
    await t.step('Soulshift triggers and asks for a Spirit card', () => t.until('chooseTargets'));
    await t.step('Pick the Revenant', async () => {
      await t.dialog().locator('.card-choice').first().click();
      await t.confirm();
    });
    await t.step('Return it to the hand', async () => {
      await t.until('chooseOptional');
      await t.press(/^Yes/);
      await t.pointToHand();
    });
  },
);

film(
  {
    rule: '702.47',
    title: 'Splice',
    caption: 'The text of a card in hand is added to an Arcane spell.',
    me: { hand: ['chant', 'scorch'], battlefield: ['forest', 'mountain'] },
  },
  async (t) => {
    await t.step('Cast an Arcane spell that gives 1 life', () => t.cast('Chant'));
    await t.step('Splice the Scorch onto it for {R}', async () => {
      await t.asked('chooseHandCards');
      await t.pickInHand('Scorch');
      await t.press(/^Splice/);
    });
    await t.step('The added text needs a target', async () => {
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Both effects happen, and the Scorch stays in the hand', async () => {
      await t.resolve();
      await t.pointToHand();
    });
  },
);

film(
  {
    rule: '702.48',
    title: 'Offering',
    caption: 'Sacrifice a Spirit to pay a part of the cost.',
    me: { hand: ['patron'], battlefield: ['kami', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {2}{G} creature with Spirit offering', () => t.cast('Reed Patron'));
    await t.step('Choose the offering', () => t.press('Cast and pay'));
    await t.step('Sacrifice the Kami: the cost drops by {G}', () => t.my('Reed Kami').click());
    await t.step('Pay the rest', () => t.pay());
    await t.step('The 5/4 enters', () => t.resolve());
  },
);

film(
  {
    rule: '702.49',
    title: 'Ninjutsu',
    caption: 'Swap an unblocked attacker for a Ninja of the hand.',
    me: {
      hand: ['infiltrator'],
      battlefield: ['mountain'],
      tokens: [token('Small Goat', 1, 1), token('Plain Raider', 2, 2)],
    },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with both creatures', () => t.attack('Small Goat', 'Plain Raider'));
    await t.untilStep('declareBlockers');
    await t.step('No blocks: click the card with ninjutsu {R}', async () => {
      await t.asked('priority');
      await t.cast('Infiltrator');
      await t.choose(/Ninjutsu/);
    });
    await t.step('Return the Goat to the hand', async () => {
      await t.my('Small Goat').click();
      await t.pay();
    });
    await t.step('The Ninja enters tapped and attacking', () => t.resolve());
    await t.step('Seat 2 takes 3 and 2 damage', () => t.pass());
  },
);

film(
  {
    rule: '702.50',
    title: 'Epic',
    caption: 'No more spells, but a copy of this one in each upkeep.',
    me: { hand: ['hymn', 'zap'], battlefield: ['mountain'] },
  },
  async (t) => {
    await t.step('Cast a spell with epic that gives 6 life', async () => {
      await t.cast('Hymn');
      await t.pay();
    });
    await t.step('It resolves: Seat 1 casts no more spells', () => t.resolve());
    await t.step('The next upkeep copies the spell', () => t.nextTurn('draw'));
    await t.step('Seat 1 gained 6 life again');
  },
);
