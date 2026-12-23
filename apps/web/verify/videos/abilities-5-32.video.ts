import { test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

film(
  {
    rule: '702.5',
    title: 'Enchant',
    caption: 'An Aura says what it can enchant, and stays attached to it.',
    me: { hand: ['rampart'], tokens: [token('Plain Elf', 1, 1)], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast an Aura with enchant creature', () => t.cast('Rampart'));
    await t.step('Only the creature is a legal target, not the land', () =>
      t.my('Plain Elf').click(),
    );
    await t.step('The Aura is attached: the Elf gets +2/+2', () => t.resolve());
  },
);

film(
  {
    rule: '702.6',
    title: 'Equip',
    caption: 'An Equipment moves to another creature with its equip ability.',
    me: { battlefield: ['blade'], tokens: [token('Plain Elf', 1, 1), token('Plain Ogre', 3, 3)] },
  },
  async (t) => {
    await t.step('Click the Equipment to use equip', () => t.my('Blade').click());
    await t.step('Pick the Elf', () => t.my('Plain Elf').click());
    await t.step('The Elf has the Blade: it is a 2/2', () => t.resolve());
    await t.step('Equip again', () => t.page.locator('.bf-attach').first().click());
    await t.step('Pick the Ogre', () => t.my('Plain Ogre').click());
    await t.step('The Blade moves: the Ogre is a 4/4', () => t.resolve());
  },
);

film(
  {
    rule: '702.8',
    title: 'Flash',
    caption: 'A creature with flash is cast in the turn of the opponent.',
    me: { hand: ['pounce'] },
    before: (t) => t.untilStep('upkeep', t.opp),
  },
  async (t) => {
    await t.step('It is the upkeep of Seat 2. Seat 1 casts a creature with flash', () =>
      t.cast('Pouncer'),
    );
    await t.step('The Pouncer enters in the turn of the opponent', () => t.resolve());
  },
);

film(
  {
    rule: '702.10',
    title: 'Haste',
    caption: 'A creature with haste attacks in the turn it enters.',
    me: { hand: ['clinger', 'squire'] },
  },
  async (t) => {
    await t.step('Cast a creature without haste', async () => {
      await t.cast('Squire');
      await t.resolve();
    });
    await t.step('Cast a creature with haste', async () => {
      await t.cast('Clinger');
      await t.resolve();
    });
    await t.step('Go to combat', () => t.untilStep('declareAttackers'));
    await t.step('Only the Clinger with haste is outlined and can attack', () =>
      t.attack('Clinger'),
    );
    await t.step('It deals its damage in the turn it entered', () => t.untilStep('postCombatMain'));
  },
);

film(
  {
    rule: '702.11',
    title: 'Hexproof',
    caption: 'An opponent cannot target a creature with hexproof.',
    me: { hand: ['zap'] },
    opp: { tokens: [token('Veiled Elf', 2, 2, ['hexproof']), token('Plain Elf', 2, 2)] },
  },
  async (t) => {
    await t.step('Cast a spell that deals 2 damage to any target', () => t.cast('Zap'));
    await t.step('A click on the Elf with hexproof does nothing', () =>
      t.their('Veiled Elf').click(),
    );
    await t.step('The other Elf is a legal target', () => t.their('Plain Elf').click());
    await t.step('The spell resolves: the Plain Elf dies', () => t.resolve());
  },
);

film(
  {
    rule: '702.14',
    title: 'Landwalk',
    caption: 'Islandwalk: no blocks while the defender controls an Island.',
    me: { battlefield: ['wader'], tokens: [token('Plain Raider', 2, 2)] },
    opp: { battlefield: ['island'], tokens: [token('Plain Ogre', 3, 3)] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('The Wader has islandwalk, and Seat 2 has an Island', () =>
      t.attack('Wader', 'Plain Raider'),
    );
    await t.block('The Ogre can block only the Raider', ['Plain Ogre', 'Plain Raider']);
    await t.step('The Wader deals its damage to Seat 2', () => t.pass());
  },
);

film(
  {
    rule: '702.16',
    title: 'Protection',
    caption: 'Protection from a color stops spells of that color.',
    me: { hand: ['warding'], tokens: [token('Plain Elf', 1, 1)] },
    opp: { hand: ['flare'], battlefield: ['mountain'], tokens: [token('Plain Ogre', 3, 3)] },
  },
  async (t) => {
    await t.step('Cast a spell that gives protection from a color', () => t.cast('Warding'));
    await t.step('Target the Elf', () => t.my('Plain Elf').click());
    await t.step('The spell asks for the color', () => t.until('chooseColorChoice'));
    await t.step('Choose red', async () => {
      await t.choose(/red/i);
      if (await t.dialog().isVisible()) await t.confirm();
    });
    await t.step('The Elf has protection from red. Seat 2 casts a red spell', async () => {
      await t.pass();
      await t.see(t.opp);
      await t.cast('Flare');
    });
    await t.step('A click on the Elf does nothing: it is no legal target', () =>
      t.their('Plain Elf').click(),
    );
  },
);

film(
  {
    rule: '702.18',
    title: 'Shroud',
    caption: 'Nobody can target a creature with shroud, not even its controller.',
    me: {
      hand: ['bulk'],
      tokens: [token('Hidden Elf', 2, 2, ['shroud']), token('Plain Elf', 2, 2)],
    },
  },
  async (t) => {
    await t.step('Cast a spell that doubles a creature', () => t.cast('Bulk'));
    await t.step('A click on your own Elf with shroud does nothing', () =>
      t.my('Hidden Elf').click(),
    );
    await t.step('The other Elf is a legal target', () => t.my('Plain Elf').click());
    await t.step('The Plain Elf is a 4/4', () => t.resolve());
  },
);

film(
  {
    rule: '702.19',
    title: 'Trample',
    caption: 'Damage beyond what kills the blocker goes to the player.',
    me: { tokens: [token('Huge Boar', 6, 6, ['trample'])] },
    opp: { tokens: [token('Plain Ogre', 2, 2)] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('The 6/6 with trample attacks', () => t.attack('Huge Boar'));
    await t.block('Seat 2 blocks with a 2/2', ['Plain Ogre', 'Huge Boar']);
    await t.step('Go to combat damage', async () => {
      await t.pass();
      await t.asked('assignCombatDamage');
    });
    await t.step('Assign 2 to the Ogre and the other 4 to Seat 2', () => t.confirm());
    await t.step('The Ogre dies, and Seat 2 loses 4 life');
  },
);

film(
  {
    rule: '702.21',
    title: 'Ward',
    caption: 'A spell of an opponent is countered unless the ward cost is paid.',
    me: { hand: ['zap', 'haggler'] },
    opp: { battlefield: ['haggler'] },
  },
  async (t) => {
    await t.step('The Haggler of Seat 2 has "Ward: discard a card"', () => t.cast('Zap'));
    await t.step('Target the Haggler', () => t.their('Haggler').click());
    await t.step('Ward triggers and asks for its cost', () => t.until('payUnless'));
    await t.step('Discard a card to pay it', () => t.choose(/discard/i));
    await t.step('The spell resolves', () => t.resolve());
  },
);

film(
  {
    rule: '702.22',
    title: 'Banding',
    caption: 'Creatures attack as a band, and the attacker splits the damage.',
    me: { tokens: [token('Band Captain', 1, 1, ['banding']), token('Tall Giant', 5, 5)] },
    opp: { tokens: [token('Plain Ogre', 4, 4)] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Declare the Captain with banding', () => t.my('Band Captain').click());
    await t.step('Start a band with it', () => t.press('Band: Band Captain'));
    await t.step('Add the Giant to the band', async () => {
      await t.my('Tall Giant').click();
      await t.press('Done');
    });
    await t.step('Both attack as Band 1', () => t.press(/^Attack \(/));
    await t.block('Seat 2 blocks the Captain, which blocks the whole band', [
      'Plain Ogre',
      'Band Captain',
    ]);
    await t.step('Go to combat damage', async () => {
      await t.pass();
      await t.until('assignCombatDamage');
    });
    await t.step('The attacker decides how the blocker and the band deal damage', () =>
      t.confirm(),
    );
    await t.step('The damage is dealt', async () => {
      if (await t.dialog().isVisible()) await t.confirm();
    });
  },
);

film(
  {
    rule: '702.24',
    title: 'Cumulative upkeep',
    caption: 'The cost grows each upkeep. Without it the permanent is sacrificed.',
    me: { battlefield: ['tithe'] },
  },
  async (t) => {
    await t.step('The Tithe has "Cumulative upkeep: pay 1 life"', () => t.my('Tithe').hover());
    await t.step('The next upkeep adds an age counter and asks for 1 life', async () => {
      await t.nextTurn('upkeep');
      await t.until('payUnless');
    });
    await t.step('Pay 1 life', () => t.choose(/pay/i));
    await t.step('One turn later, there are two age counters', async () => {
      await t.nextTurn('upkeep');
      await t.until('payUnless');
    });
    await t.step('Pay 2 life', () => t.choose(/pay/i));
  },
);

film(
  {
    rule: '702.26',
    title: 'Phasing',
    caption: 'The permanent phases out in one turn and in again in the next.',
    me: { battlefield: ['isle'] },
  },
  async (t) => {
    await t.step('The Drifting Isle has phasing', () => t.my('Drifting Isle').hover());
    await t.step('It phases out in the next untap step of its controller', () =>
      t.nextTurn('preCombatMain'),
    );
    await t.step('While it is phased out, it is treated as not there');
    await t.step('One turn later it phases in again', () => t.nextTurn('preCombatMain'));
  },
);

film(
  {
    rule: '702.27',
    title: 'Buyback',
    caption: 'The extra cost returns the spell to the hand as it resolves.',
    me: { hand: ['refrain'], battlefield: ['forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with buyback {2}', () => t.cast('Refrain'));
    await t.step('Choose to pay buyback', () => t.choose(/Buyback/));
    await t.step('Cast it for the full cost', async () => {
      await t.press('Cast and pay');
      await t.pay();
    });
    await t.step('It resolves, and the card is back in the hand', async () => {
      await t.resolve();
      await t.pointToHand();
    });
  },
);

film(
  {
    rule: '702.29',
    title: 'Cycling',
    caption: 'Pay the cost and discard the card to draw a card.',
    me: { hand: ['drifter'], battlefield: ['forest'], library: ['forest'] },
  },
  async (t) => {
    await t.step('Click the card with cycling {G}', () => t.cast('Drifter'));
    await t.step('Choose cycling', () => t.choose(/Cycling/));
    await t.step('Pay {G}: the card is discarded', () => t.pay());
    await t.step('Its trigger gives 1 life, and cycling draws a card', async () => {
      await t.resolve();
      await t.pointToHand();
    });
  },
);

film(
  {
    rule: '702.30',
    title: 'Echo',
    caption: 'In the next upkeep, pay the echo cost or sacrifice the permanent.',
    me: { hand: ['rumor', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a creature with "Echo: discard a card"', () => t.cast('Rumor'));
    await t.step('It enters', () => t.resolve());
    await t.step('In the next upkeep, echo asks for its cost', async () => {
      await t.nextTurn('upkeep');
      await t.until('payUnless');
    });
    await t.step('Discard a card to keep the creature', () => t.choose(/discard/i));
    await t.step('The Rumor stays on the battlefield');
  },
);

film(
  {
    rule: '702.32',
    title: 'Fading',
    caption: 'It loses a fade counter each upkeep, and is sacrificed without one.',
    me: { hand: ['candle'] },
  },
  async (t) => {
    await t.step('Cast a creature with fading 2', () => t.cast('Candle'));
    await t.step('It enters with two fade counters', () => t.resolve());
    await t.step('Upkeep: one counter is removed', () => t.nextTurn('draw'));
    await t.step('Upkeep: the last counter is removed', () => t.nextTurn('draw'));
    await t.step('Upkeep: there is no counter, so it is sacrificed', () => t.nextTurn('draw'));
  },
);
