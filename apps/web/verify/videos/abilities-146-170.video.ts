import { expect, test } from '../../e2e/fixtures';
import { fillStartForm } from '../../e2e/start_form';
import {
  currentView,
  keepEveryHand,
  sendDecision,
  switchPov,
  takeSeat,
} from '../../e2e/table_helpers';
import { video } from '../video';
import { film, Table, token } from './play';

test.describe.configure({ timeout: 180_000 });

const elf = token('Plain Elf', 1, 1);
const ogre = token('Plain Ogre', 3, 3);

test('702.124 Partner', async ({ page }) => {
  const deck = 'Video 702.124 Partner';
  await page.request.post('/api/decks', {
    data: {
      name: deck,
      format: 'commander',
      text: 'Commander\n1 Synthetic Partner Alpha\n1 Synthetic Partner Beta\nDeck\n49 Synthetic Mountain\n49 Synthetic Island',
    },
  });
  for (let seed = 1; ; seed++) {
    await page.goto('/');
    await fillStartForm(page, [deck, deck], { seed, format: 'commander' });
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10_000 });
    await keepEveryHand(page);
    if ((await currentView(page))?.activePlayer === 0) break;
  }
  await takeSeat(page, 0);
  await expect.poll(async () => (await currentView(page))?.step).toBe('preCombatMain');
  await switchPov(page, 'sandbox');
  const hand = async () => (await currentView(page))?.players[0]?.hand ?? [];
  for (const group of await hand()) {
    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: 0 },
        toZone: { kind: 'battlefield' },
        groupId: group.id,
        qty: group.qty,
      },
      true,
    );
  }
  await expect.poll(async () => (await hand()).length).toBe(0);
  await takeSeat(page, 0);
  const t = new Table(page, 0, 1);
  await video(
    page,
    {
      rule: '702.124',
      title: 'Partner',
      caption: 'Two commanders with partner lead one deck.',
    },
    async (step, skip) => {
      t.step = step;
      t.skip = skip;
      await step('Both partners wait in the command zone', () => t.pointToOutside());
      await step('Cast the first one', async () => {
        await t.castFromOutside('Partner Alpha');
        await t.pay();
      });
      await step('It enters', () => t.resolve());
      await step('Cast the second one', async () => {
        await t.castFromOutside('Partner Beta');
        await t.pay();
      });
      await step('Seat 1 has both commanders on the battlefield', () => t.resolve());
      await t.shows(t.my('Synthetic Partner Alpha'), '3/2');
      await t.shows(t.my('Synthetic Partner Beta'), '2/3');
    },
  );
});

film(
  {
    rule: '702.146',
    title: 'Disturb',
    caption: 'Cast the card from the graveyard with its back face up.',
    me: { graveyard: ['wraithling'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('A creature with disturb {G} is in the graveyard. Click it', () =>
      t.castFromOutside('(Wraithling|Apparition)'),
    );
    await t.step('Pay {G}', () => t.pay());
    await t.step('Its back face enters, a 2/2 with flying', () => t.resolve());
    await t.shows(t.my('Synthetic Apparition'), '2/2');
  },
);

film(
  {
    rule: '702.147',
    title: 'Decayed',
    caption: 'It cannot block, and it is sacrificed after it attacks.',
    me: { battlefield: ['shambler'] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('The 3/3 with decayed attacks', () => t.attack('Synthetic Shambler'));
    await t.step('It deals 3 damage', () => t.untilStep('combatDamage'));
    await t.lives(20, 17);
    await t.step('At the end of combat it is sacrificed', async () => {
      await t.untilStep('endOfCombat');
      await t.resolve();
    });
    await t.shows(t.my('Synthetic Shambler'), null);
  },
);

film(
  {
    rule: '702.148',
    title: 'Cleave',
    caption: 'Pay the cleave cost, and the text in square brackets is removed.',
    me: { hand: ['severing', 'severing'], battlefield: ['forest', 'forest', 'forest'] },
    opp: { tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast "Destroy target creature [with power 2 or less]"', () => t.cast('Severing'));
    await t.step('For {G}, only the 1/1 is a legal target', async () => {
      await t.choose(/^(?!.*Cleave)/);
      await t.confirm();
      await t.asked('chooseTargets');
      await t.their('Plain Elf').click();
      await t.pay();
    });
    await t.step('The Elf dies', () => t.resolve());
    await t.shows(t.their('Plain Elf'), null);
    await t.step('Cast it again. Only the cleave cost {1}{G} has a legal target now', () =>
      t.cast('Severing'),
    );
    await t.step('Without the words in brackets, it can target the 3/3', async () => {
      await t.asked('chooseTargets');
      await t.their('Plain Ogre').click();
      await t.pay();
    });
    await t.step('The Ogre dies', () => t.resolve());
    await t.shows(t.their('Plain Ogre'), null);
  },
);

film(
  {
    rule: '702.150',
    title: 'Compleated',
    caption: 'It enters with two fewer loyalty counters for each Phyrexian mana paid with life.',
    me: { hand: ['mindbender'], battlefield: ['forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a planeswalker for {1}{G/P}{G/P}. Its loyalty is 6', () =>
      t.cast('Mindbender'),
    );
    await t.step('Three lands can pay it all. Pay 2 life for one {G/P} instead', () =>
      t.press('Pay 2 life for {G/P}'),
    );
    await t.step('Two lands pay the rest', () => t.pay());
    await t.step('It enters with 4 loyalty counters', () => t.resolve());
    await t.lives(18, 20);
    await t.shows(t.my('Synthetic Mindbender'), '4');
  },
);

film(
  {
    rule: '702.151',
    title: 'Reconfigure',
    caption: 'The creature becomes an Equipment on another creature, and back.',
    me: { battlefield: ['latcher', 'forest', 'forest'], tokens: [elf] },
  },
  async (t) => {
    await t.step('Click the 1/1 with reconfigure {G}', () => t.my('Synthetic Latcher').click());
    await t.step('Attach it to the Elf', async () => {
      await t.choose(/: Attach/);
      await t.asked('chooseTargets');
      await t.my('Plain Elf').click();
      await t.pay();
    });
    await t.step('It is no creature now, and the Elf gets +2/+3', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '3/4');
    await t.step('Click it again to unattach it', async () => {
      await t.press(/Synthetic Latcher, attached/);
      await t.choose(/: Unattach/);
      await t.pay();
    });
    await t.step('It is a 1/1 creature again', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '1/1');
    await t.shows(t.my('Synthetic Latcher'), '1/1');
  },
);

film(
  {
    rule: '702.152',
    title: 'Blitz',
    caption: 'A cheaper cost gives haste, a sacrifice at the end of the turn, and a card.',
    me: { hand: ['daredevil'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a {4}{G} creature with blitz {G}', () => t.cast('Daredevil'));
    await t.step('Choose blitz and pay', async () => {
      await t.choose(/Blitz/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters with haste', () => t.resolve());
    await t.step('It attacks at once', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Synthetic Daredevil');
    });
    await t.step('It deals 4 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 16);
    await t.step('At the end step it is sacrificed', async () => {
      await t.untilStep('endStep');
      await t.resolve();
    });
    await t.shows(t.my('Synthetic Daredevil'), null);
    await t.step('Its other trigger drew a card', () => t.pointToHand());
    await expect(t.page.locator('.hand .hand-card')).toHaveCount(1);
  },
);

film(
  {
    rule: '702.153',
    title: 'Casualty',
    caption: 'Sacrifice a creature as you cast the spell to copy it.',
    me: { hand: ['echo'], tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell with casualty 1 that gives 3 life', () => t.cast('Echo'));
    await t.step('Choose to pay casualty', async () => {
      await t.choose(/Casualty/);
      await t.confirm();
    });
    await t.step('Sacrifice the Elf', async () => {
      await t.asked('chooseSacrifice');
      await t.my('Plain Elf').click();
      await t.press(/^Sacrifice/);
    });
    await t.step('The spell and its copy give 6 life', () => t.resolve());
    await t.lives(26, 20);
    await t.shows(t.my('Plain Elf'), null);
  },
);

film(
  {
    rule: '702.154',
    title: 'Enlist',
    caption: 'As it attacks, tap a creature that stays home and add its power.',
    me: { battlefield: ['marshal'], tokens: [elf, ogre] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with the 1/1 that has enlist', () => t.attack('Synthetic Marshal'));
    await t.step('Tap the Ogre, which does not attack', async () => {
      await t.asked('choosePermanent');
      await t.my('Plain Ogre').click();
    });
    await t.step('The Marshal gets +3/+0', () => t.resolve());
    await t.shows(t.my('Synthetic Marshal'), '4/1');
    await t.step('It deals 4 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 16);
  },
);

film(
  {
    rule: '702.155',
    title: 'Read ahead',
    caption: 'The Saga starts on the chapter that you choose.',
    me: { hand: ['prologue'] },
  },
  async (t) => {
    await t.step('Cast a Saga with read ahead', async () => {
      await t.cast('Prologue');
      await t.passUntilShown(t.dialog());
    });
    await t.step('Choose chapter II', async () => {
      await t.choose(/^II\b/);
      await t.confirm();
    });
    await t.step('Chapter II gives 2 life. Chapter I is left out', () => t.resolve());
    await t.lives(22, 20);
    await t.nextTurn('preCombatMain');
    await t.step('On the next turn, chapter III gives 8 life', () => t.resolve());
    await t.lives(30, 20);
    await t.shows(t.my('Synthetic Prologue'), null);
  },
);

film(
  {
    rule: '702.156',
    title: 'Ravenous',
    caption: 'It enters with X +1/+1 counters, and draws a card when X is 5 or more.',
    me: {
      hand: ['swallower'],
      battlefield: ['forest', 'forest', 'forest', 'forest', 'forest', 'forest'],
    },
  },
  async (t) => {
    await t.step('Cast a 1/1 with ravenous for {X}{G}', () => t.cast('Swallower'));
    await t.step('Choose 5 for X', async () => {
      await t.asked('chooseX');
      await t.dialog().getByRole('textbox').fill('5');
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters as a 6/6 and draws a card', () => t.resolve());
    await t.shows(t.my('Synthetic Swallower'), '6/6');
    await t.step('The new card is in the hand', () => t.pointToHand());
    await expect(t.page.locator('.hand .hand-card')).toHaveCount(1);
  },
);

film(
  {
    rule: '702.157',
    title: 'Squad',
    caption: 'Pay the squad cost any number of times for that many token copies.',
    me: { hand: ['platoon'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a 1/1 with squad {G}', () => t.cast('Platoon'));
    await t.step('Pay squad two times', async () => {
      const more = t
        .dialog()
        .getByRole('button', { name: /more|increase|\+/i })
        .first();
      await more.click();
      await more.click();
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters, and squad triggers', () => t.pass());
    await t.step('Two token copies enter', () => t.resolve());
    await expect(
      t.page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Platoon' }),
    ).toHaveCount(2);
  },
);

film(
  {
    rule: '702.158',
    title: 'Space sculptor',
    caption: 'Each creature is in the alpha, beta or gamma sector.',
    me: { hand: ['chartist'], tokens: [elf] },
    opp: { tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a creature with space sculptor', () => t.cast('Chartist'));
    await t.step('It enters, and each player chooses sectors', () => t.until('chooseSector'));
    await t.see(t.opp);
    await t.step('Seat 2 clicks its Ogre once for Alpha', async () => {
      await t.my('Plain Ogre').click();
      await t.press('Confirm sectors');
    });
    await t.see(t.me);
    await t.step('Seat 1: one click for Alpha, two clicks for Beta', async () => {
      await t.asked('chooseSector');
      await t.my('Plain Elf').click();
      await t.my('Synthetic Chartist').click();
      await t.my('Synthetic Chartist').click();
      await t.press('Confirm sectors');
    });
    await t.step('Each creature shows its sector');
    await t.shows(t.my('Plain Elf'), 'Alpha');
    await t.shows(t.my('Synthetic Chartist'), 'Beta');
    await t.shows(t.their('Plain Ogre'), 'Alpha');
  },
);

film(
  {
    rule: '702.159',
    title: 'Visit and prize',
    caption: 'A roll with a lit number visits the Attraction, which can give its prize.',
    me: { hand: ['midway'], deck: '1 Synthetic Prizebooth' },
    before: async (t) => {
      await t.cast('Midway');
      await t.resolve();
      await t.nextTurn('draw');
    },
  },
  async (t) => {
    await t.step('An Attraction with the lit numbers 2 to 6', () =>
      t.my('Synthetic Prizebooth').hover(),
    );
    await t.step('The main phase starts with a roll of the die', () => t.pass());
    await t.step('A lit number: the visit gives 2 life and claims the prize', () => t.resolve());
    await t.lives(22, 20);
    await t.step('The prize draws two cards and sacrifices the Attraction', () => t.pointToHand());
    await t.shows(t.my('Synthetic Prizebooth'), null);
  },
);

film(
  {
    rule: '702.160',
    title: 'Prototype',
    caption: 'Cast it as a smaller creature for a smaller cost.',
    me: { hand: ['automaton'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {6} 5/5 with prototype {1}{G}', () => t.cast('Automaton'));
    await t.step('Choose the prototype and pay', async () => {
      await t.choose(/Prototype/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters as a green 2/3 with trample', () => t.resolve());
    await t.shows(t.my('Synthetic Automaton'), '2/3');
  },
);

film(
  {
    rule: '702.161',
    title: 'Living metal',
    caption: 'The Vehicle is also a creature during your turn.',
    me: { hand: ['rover'], battlefield: ['forest'] },
    before: async (t) => {
      await t.cast('Rover');
      await t.choose(/More Than Meets the Eye/i);
      await t.confirm();
      await t.pay();
      await t.resolve();
      await t.nextTurn('declareAttackers');
    },
  },
  async (t) => {
    await t.step('It is your turn, so the Vehicle with living metal is a creature', () =>
      t.attack('Synthetic Hauler'),
    );
    await t.step('It attacks without a crew: 6 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 14);
    await t.nextTurn('preCombatMain', t.opp);
    await t.step('In the turn of Seat 2 it is no creature', () => t.my('Synthetic Hauler').hover());
  },
);

film(
  {
    rule: '702.162',
    title: 'More Than Meets the Eye',
    caption: 'Cast the card converted, with its back face up, for another cost.',
    me: { hand: ['rover'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a {4}{G} Robot that has the ability for {G}', () => t.cast('Rover'));
    await t.step('Choose to cast it converted', async () => {
      await t.choose(/More Than Meets the Eye/i);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters as the Vehicle of its back face', () => t.resolve());
    await t.shows(t.my('Synthetic Hauler'), '6/5');
  },
);

film(
  {
    rule: '702.163',
    title: 'For Mirrodin!',
    caption: 'The Equipment enters with a 2/2 Rebel that carries it.',
    me: { hand: ['warbanner'] },
  },
  async (t) => {
    await t.step('Cast an Equipment with "For Mirrodin!"', () => t.cast('Warbanner'));
    await t.step('It enters, and its ability triggers', () => t.pass());
    await t.step('A 2/2 Rebel enters with the Equipment attached: 3/3', () => t.resolve());
    await t.shows(t.my('Rebel'), '3/3');
  },
);

film(
  {
    rule: '702.165',
    title: 'Backup',
    caption: 'Put the counter on another creature, and it gets the abilities too.',
    me: { hand: ['preceptor'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a 1/1 with backup 1 and flying', () => t.cast('Preceptor'));
    await t.step('Its trigger targets a creature: pick the Ogre', async () => {
      await t.until('chooseTargets');
      await t.my('Plain Ogre').click();
    });
    await t.step('The Ogre gets a +1/+1 counter, and flying until end of turn', () => t.resolve());
    await t.shows(t.my('Plain Ogre'), '4/4');
    await t.step('Attack with it', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Plain Ogre');
    });
    await t.step('It deals 4 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 16);
  },
);

film(
  {
    rule: '702.166',
    title: 'Bargain',
    caption: 'Sacrifice an artifact, enchantment or token for a better effect.',
    me: { hand: ['compact'], tokens: [elf, ogre] },
  },
  async (t) => {
    await t.step('Cast a spell with bargain', () => t.cast('Compact'));
    await t.step('Choose to bargain', async () => {
      await t.choose(/Bargain/);
      await t.confirm();
    });
    await t.step('Sacrifice the Elf, which is a token', async () => {
      await t.asked('chooseSacrifice');
      await t.my('Plain Elf').click();
      await t.press(/^Sacrifice/);
    });
    await t.step('It gives 7 life, not 1', () => t.resolve());
    await t.lives(27, 20);
  },
);

film(
  {
    rule: '702.167',
    title: 'Craft',
    caption: 'Exile the artifact with materials, and it returns with its back face up.',
    me: { battlefield: ['kiln', 'forest'], graveyard: ['shambler'], tokens: [elf] },
  },
  async (t) => {
    await t.step('Click the artifact: craft with one or more creatures', () =>
      t.my('Synthetic Kiln').click(),
    );
    await t.step('Use the Elf from the table', async () => {
      await t.asked('chooseSacrifice');
      await t.my('Plain Elf').click();
      await t.press(/^Exile/);
    });
    await t.step('And a creature card from the graveyard', async () => {
      await t.asked('chooseGraveyardCards');
      await t.choose(/Synthetic Shambler/);
      await t.confirm();
    });
    await t.step('Pay {G}', () => t.pay());
    await t.step('It returns as a 5/5 Golem', () => t.resolve());
    await t.shows(t.my('Synthetic Effigy'), '5/5');
  },
);

film(
  {
    rule: '702.168',
    title: 'Disguise',
    caption: 'Cast the card face down as a 2/2 with ward {2}, and turn it up later.',
    me: { hand: ['impostor'], battlefield: ['forest', 'forest', 'forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {5}{G} 5/5 with disguise {1}{G}', () => t.cast('Impostor'));
    await t.step('Choose face down, for {3}', async () => {
      await t.choose(/Face down/);
      await t.confirm();
      await t.pay();
    });
    await t.step('A face-down 2/2 with ward {2} enters', () => t.resolve());
    await t.step('Click it to turn it face up for {1}{G}', async () => {
      await t.page.locator('.viewer-seat-area .bf-tile.face-down').click();
      await t.pay();
    });
    await t.shows(t.my('Synthetic Impostor'), '5/5');
    await t.step('It is the 5/5, and its trigger gives 3 life', () => t.resolve());
    await t.lives(23, 20);
  },
);

film(
  {
    rule: '702.169',
    title: 'Solved',
    caption: 'The solved ability works only while the Case is solved.',
    me: { hand: ['casebook'], tokens: [elf] },
  },
  async (t) => {
    await t.step('Cast a Case. To solve it, control a creature', () => t.cast('Casebook'));
    await t.step('It is not solved yet, so the Elf is a 1/1', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '1/1');
    await t.step('At the end step the Case is solved', async () => {
      await t.untilStep('endStep');
      await t.resolve();
    });
    await t.step('Its solved ability gives the Elf +1/+1');
    await t.shows(t.my('Plain Elf'), '2/2');
  },
);

film(
  {
    rule: '702.170',
    title: 'Plot',
    caption: 'Pay the plot cost to exile the card, and cast it free on a later turn.',
    me: { hand: ['rustler'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Click a {4}{G} creature with plot {G}', () => t.cast('Rustler'));
    await t.step('Plot it for {G}', async () => {
      await t.choose(/Plot/);
      await t.pay();
    });
    await t.step('It waits face up in exile', () => t.pointToOutside());
    await t.nextTurn('preCombatMain');
    await t.step('On the next turn, cast it for no mana', () => t.castFromOutside('Rustler'));
    await t.step('The 4/4 enters', () => t.resolve());
    await t.shows(t.my('Synthetic Rustler'), '4/4');
  },
);
