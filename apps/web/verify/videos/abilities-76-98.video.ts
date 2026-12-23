import { test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

film(
  {
    rule: '702.76',
    title: 'Prowl',
    caption: 'It costs less after a Rogue dealt combat damage to a player.',
    me: {
      hand: ['cutpurse'],
      battlefield: ['mountain'],
      tokens: [token('Plain Thief', 2, 2, [], { subtypes: ['Rogue'] })],
    },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with a Rogue', () => t.attack('Plain Thief'));
    await t.step('It deals combat damage to Seat 2', () => t.untilStep('postCombatMain'));
    await t.step('Cast a {3}{R} Rogue with prowl {R}', () => t.cast('Cutpurse'));
    await t.step('Choose prowl', async () => {
      await t.choose(/Prowl/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters for one mana', () => t.resolve());
  },
);

film(
  {
    rule: '702.77',
    title: 'Reinforce',
    caption: 'Discard the card to put +1/+1 counters on a creature.',
    me: { hand: ['mentor'], battlefield: ['forest'], tokens: [token('Plain Elf', 1, 1)] },
  },
  async (t) => {
    await t.step('Click the card with "Reinforce 2 for {G}"', () => t.cast('Mentor'));
    await t.step('Choose reinforce', () => t.choose(/Reinforce/));
    await t.step('Target the Elf', async () => {
      await t.my('Plain Elf').click();
      await t.pay();
    });
    await t.step('The Elf gets two +1/+1 counters', () => t.resolve());
  },
);

film(
  {
    rule: '702.78',
    title: 'Conspire',
    caption: 'Tap two creatures that share a color with the spell to copy it.',
    me: {
      hand: ['accord'],
      battlefield: ['forest'],
      tokens: [
        token('First Elf', 1, 1, [], { colors: ['green'] }),
        token('Second Elf', 1, 1, [], { colors: ['green'] }),
        token('Third Elf', 1, 1, [], { colors: ['green'] }),
      ],
    },
  },
  async (t) => {
    await t.step('Cast a green spell with conspire', () => t.cast('Accord'));
    await t.step('Pay conspire', async () => {
      await t.dialog().getByRole('checkbox').first().click();
      await t.press('Cast and pay');
    });
    await t.step('Target the First Elf', () => t.my('First Elf').click());
    await t.step('Tap the two other Elves', async () => {
      await t.my('Second Elf').click();
      await t.my('Third Elf').click();
      const confirm = t.page.getByRole('button', { name: /^(Tap|Confirm)/ });
      if (await confirm.isVisible()) await confirm.click();
      await t.pay();
    });
    await t.step('The copy can have a new target: the Second Elf', async () => {
      await t.until('chooseTargets');
      await t.my('Second Elf').click();
    });
    await t.step('Both get +1/+5', () => t.resolve());
  },
);

film(
  {
    rule: '702.79',
    title: 'Persist',
    caption: 'It returns with a -1/-1 counter when it dies without one.',
    me: { hand: ['quell', 'quell'], battlefield: ['stayer'] },
  },
  async (t) => {
    await t.step('Destroy the 3/3 with persist', async () => {
      await t.cast('Quell');
      await t.my('Stayer').click();
    });
    await t.step('Persist returns it with a -1/-1 counter', () => t.resolve());
    await t.step('Destroy it again', async () => {
      await t.cast('Quell');
      await t.my('Stayer').click();
    });
    await t.step('It had a -1/-1 counter, so it stays in the graveyard', () => t.resolve());
  },
);

film(
  {
    rule: '702.81',
    title: 'Retrace',
    caption: 'Cast the card from the graveyard by discarding a land too.',
    me: { hand: ['forest', 'forest'], battlefield: ['forest'], graveyard: ['ditty'] },
  },
  async (t) => {
    await t.step('A card with retrace is in the graveyard: click it', () =>
      t.castFromOutside('Ditty'),
    );
    await t.step('Discard a land from the hand', async () => {
      await t.pickInHand('Forest');
      await t.press(/^(Discard|Confirm)/);
      await t.pay();
    });
    await t.step('It resolves: 2 life. It can be cast again later', () => t.resolve());
  },
);

film(
  {
    rule: '702.82',
    title: 'Devour',
    caption: 'Sacrifice creatures as it enters for +1/+1 counters.',
    me: {
      hand: ['gorger'],
      battlefield: ['forest', 'forest'],
      tokens: [token('Plain Goat', 1, 1), token('Small Runt', 1, 1), token('Plain Ogre', 3, 3)],
    },
  },
  async (t) => {
    await t.step('Cast a 2/2 with devour 2', async () => {
      await t.cast('Gorger');
      await t.pay();
    });
    await t.step('As it enters, it asks what to devour', () => t.until('chooseSacrifice'));
    await t.step('Pick the Goat and the Runt', async () => {
      await t.my('Plain Goat').click();
      await t.my('Small Runt').click();
    });
    await t.step('Two creatures give four counters: it is a 6/6', () =>
      t.page.getByRole('button', { name: 'Devour', exact: true }).click(),
    );
  },
);

film(
  {
    rule: '702.84',
    title: 'Unearth',
    caption: 'It returns from the graveyard for one turn.',
    me: { battlefield: ['forest'], graveyard: ['returner'] },
  },
  async (t) => {
    await t.step('A creature with unearth {G} is in the graveyard: click it', async () => {
      await t.castFromOutside('Returner');
      const unearth = t.page.getByRole('dialog').getByRole('button', { name: /Unearth/ });
      if (await unearth.isVisible()) await unearth.click();
    });
    await t.step('Pay {G}', () => t.pay());
    await t.step('It returns with haste', () => t.resolve());
    await t.step('It attacks at once', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Returner');
    });
    await t.step('It deals 4 damage', () => t.untilStep('postCombatMain'));
    await t.step('At the end step it is exiled', () => t.nextTurn('preCombatMain', t.opp));
  },
);

film(
  {
    rule: '702.85',
    title: 'Cascade',
    caption: 'Reveal cards until a cheaper one, and cast it for free.',
    me: {
      hand: ['torrent'],
      battlefield: ['forest', 'forest', 'forest', 'forest', 'forest'],
      library: ['mantra'],
    },
  },
  async (t) => {
    await t.step('Cast a 5-mana spell with cascade', async () => {
      await t.cast('Torrent');
      await t.pay();
    });
    await t.step('Cascade exiles cards until a cheaper nonland card', () =>
      t.until('chooseOptional'),
    );
    await t.step('Cast it without paying', () => t.press(/^(Yes|Cast)/));
    await t.step('Both spells resolve: 3 and 1 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.86',
    title: 'Annihilator',
    caption: 'The defending player sacrifices permanents when it attacks.',
    me: { tokens: [token('Old Horror', 6, 6, [{ kind: 'annihilator', value: { fixed: '2' } }])] },
    opp: {
      battlefield: ['forest', 'forest'],
      tokens: [token('Plain Goat', 1, 1), token('Plain Ogre', 3, 3)],
    },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('The 6/6 with annihilator 2 attacks', () => t.attack('Old Horror'));
    await t.step('The trigger resolves, and Seat 2 decides', () => t.until('chooseSacrifice'));
    await t.step('Seat 2 picks a land and the Goat', async () => {
      await t.my('Forest').click();
      await t.my('Plain Goat').click();
    });
    await t.step('They are sacrificed', async () => {
      await t.press(/^(Sacrifice|Confirm)/);
    });
    await t.see(t.me);
  },
);

film(
  {
    rule: '702.87',
    title: 'Level up',
    caption: 'Pay for level counters, which change its size and abilities.',
    me: { battlefield: ['cadet', 'forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Click the 1/1 with level up {G}', async () => {
      await t.my('Cadet').click();
      await t.pay();
    });
    await t.step('Level 1: it is a 3/3 with trample', () => t.resolve());
    await t.step('Level it up two more times', async () => {
      for (let i = 0; i < 2; i++) {
        await t.my('Cadet').click();
        await t.pay();
        await t.resolve();
      }
    });
    await t.step('Level 3: it is a 6/6 with trample and vigilance');
  },
);

film(
  {
    rule: '702.88',
    title: 'Rebound',
    caption: 'The spell is cast again in the next upkeep.',
    me: { hand: ['mantra'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with rebound that gives 3 life', async () => {
      await t.cast('Mantra');
      await t.pay();
    });
    await t.step('It resolves and waits in exile', () => t.resolve());
    await t.step('In the next upkeep, rebound asks to cast it', async () => {
      await t.nextTurn('upkeep');
      await t.until('chooseOptional');
    });
    await t.step('Cast it for free', () => t.press(/^(Yes|Cast)/));
    await t.step('It gives 3 life again', () => t.resolve());
  },
);

film(
  {
    rule: '702.89',
    title: 'Umbra armor',
    caption: 'The Aura is destroyed instead of the creature.',
    me: {
      hand: ['shawl', 'quell'],
      battlefield: ['forest'],
      tokens: [token('Plain Elf', 2, 2)],
    },
  },
  async (t) => {
    await t.step('Put an Aura with umbra armor on the Elf', async () => {
      await t.cast('Shawl');
      await t.my('Plain Elf').click();
      await t.pay();
    });
    await t.step('The Elf is a 3/4', () => t.resolve());
    await t.step('Destroy the Elf', async () => {
      await t.cast('Quell');
      await t.my('Plain Elf').click();
    });
    await t.step('The Aura goes to the graveyard, and the Elf stays', () => t.resolve());
  },
);

film(
  {
    rule: '702.92',
    title: 'Living weapon',
    caption: 'The Equipment enters with a Germ that carries it.',
    me: { hand: ['cradle'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast an Equipment with living weapon', async () => {
      await t.cast('Cradle');
      await t.pay();
    });
    await t.step('It makes a 0/0 Germ and is attached to it: a 2/2', () => t.resolve());
  },
);

film(
  {
    rule: '702.93',
    title: 'Undying',
    caption: 'It returns with a +1/+1 counter when it dies without one.',
    me: { hand: ['quell', 'quell'], battlefield: ['riser'] },
  },
  async (t) => {
    await t.step('Destroy the 2/2 with undying', async () => {
      await t.cast('Quell');
      await t.my('Riser').click();
    });
    await t.step('Undying returns it with a +1/+1 counter', () => t.resolve());
    await t.step('Destroy it again', async () => {
      await t.cast('Quell');
      await t.my('Riser').click();
    });
    await t.step('It had a +1/+1 counter, so it stays in the graveyard', () => t.resolve());
  },
);

film(
  {
    rule: '702.94',
    title: 'Miracle',
    caption: 'Reveal it as the first card of the turn, and cast it for less.',
    me: { battlefield: ['forest'], library: ['windfall'] },
    before: (t) => t.untilStep('endStep', t.opp),
  },
  async (t) => {
    await t.step('Seat 1 draws a {5}{G} card with miracle {G}', async () => {
      await t.pass();
      await t.asked('revealDrawnCard');
    });
    await t.step('Reveal it', () => t.choose(/^Reveal/));
    await t.step('Its trigger asks to cast it', () => t.until('chooseOptional'));
    await t.step('Cast it for {G}', async () => {
      await t.press(/^(Yes|Cast)/);
      await t.pay();
    });
    await t.step('It resolves: 7 life', () => t.resolve());
  },
);

film(
  {
    rule: '702.95',
    title: 'Soulbond',
    caption: 'Two creatures are paired, and both get the bonus.',
    me: {
      hand: ['packmate'],
      battlefield: ['forest'],
      tokens: [token('Plain Elf', 1, 1), token('Plain Ogre', 3, 3)],
    },
  },
  async (t) => {
    await t.step('Cast a creature with soulbond', async () => {
      await t.cast('Packmate');
      await t.pay();
    });
    await t.step('As it enters, it asks to pair', () => t.until('chooseOptional'));
    await t.step('Yes, with the Ogre', async () => {
      await t.press(/^Yes/);
      await t.my('Plain Ogre').click();
    });
    await t.step('Both have the badge "Pair 1" and get +1/+0 and trample');
  },
);

film(
  {
    rule: '702.96',
    title: 'Overload',
    caption: 'For the overload cost it changes each creature, not one target.',
    me: {
      hand: ['chorus'],
      battlefield: ['forest', 'forest'],
      tokens: [token('Plain Elf', 1, 1), token('Plain Ogre', 3, 3)],
    },
  },
  async (t) => {
    await t.step('Cast a spell that gives a creature +3/+1', () => t.cast('Chorus'));
    await t.step('Choose overload for {1}{G}', async () => {
      await t.choose(/Overload/);
      await t.confirm();
      await t.pay();
    });
    await t.step('Each creature of Seat 1 gets +3/+1', () => t.resolve());
  },
);

film(
  {
    rule: '702.97',
    title: 'Scavenge',
    caption: 'Exile the card to give its power as +1/+1 counters.',
    me: { battlefield: ['forest'], graveyard: ['morsel'], tokens: [token('Plain Elf', 1, 1)] },
  },
  async (t) => {
    await t.step('A 3/3 with scavenge {G} is in the graveyard: click it', async () => {
      await t.castFromOutside('Morsel');
      const scavenge = t.page.getByRole('dialog').getByRole('button', { name: /Scavenge/ });
      if (await scavenge.isVisible()) await scavenge.click();
    });
    await t.step('Target the Elf', async () => {
      await t.my('Plain Elf').click();
      await t.pay();
    });
    await t.step('The Elf gets three +1/+1 counters', () => t.resolve());
  },
);

film(
  {
    rule: '702.98',
    title: 'Unleash',
    caption: 'It enters bigger, but then it cannot block.',
    me: { hand: ['brawler'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a 2/2 with unleash', async () => {
      await t.cast('Brawler');
      await t.pay();
    });
    await t.step('As it enters, it asks for the counter', () => t.until('chooseEffectOption'));
    await t.step('Take the +1/+1 counter', () => t.choose(/with a \+1\/\+1 counter/));
    await t.step('It is a 3/3 that cannot block');
  },
);
