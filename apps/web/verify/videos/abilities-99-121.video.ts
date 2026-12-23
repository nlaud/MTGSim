import { expect, test } from '../../e2e/fixtures';
import {
  creature,
  keepEveryHand,
  passToOwnMain,
  passUntil,
  seedDeck,
  sendDecision,
  startSeatsGame,
  switchPov,
  takeSeat,
} from '../../e2e/table_helpers';
import { video } from '../video';
import { film, Table, token } from './play';

test.describe.configure({ timeout: 180_000 });

const FREE = '20 Synthetic Squire';
const goat = token('Small Goat', 1, 1);

film(
  {
    rule: '702.99',
    title: 'Cipher',
    caption: 'The spell is encoded on a creature, which casts a copy when it deals combat damage.',
    me: { hand: ['whisper'], battlefield: ['forest'], tokens: [token('Plain Elf', 2, 2)] },
  },
  async (t) => {
    await t.step('Cast a spell with cipher that gives 3 life', async () => {
      await t.cast('Whisper');
      await t.pay();
    });
    await t.step('Encode it on the Elf', async () => {
      await t.until('choosePermanent');
      await t.my('Plain Elf').click();
    });
    await t.shows(t.my('Plain Elf'), 'Encoded');
    await t.step('Attack with the Elf', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Plain Elf');
    });
    await t.step('Its combat damage offers a free copy', async () => {
      await t.untilStep('combatDamage');
      await t.until('chooseOptional');
    });
    await t.step('Cast the copy', () => t.press(/^(Yes|Cast)/));
    await t.step('Seat 1 gains 3 life again', () => t.resolve());
    await t.lives(26, 18);
  },
);

film(
  {
    rule: '702.100',
    title: 'Evolve',
    caption: 'It gets a +1/+1 counter when a larger creature enters.',
    me: { hand: ['squire'], tokens: [token('Young Newt', 1, 1, [{ kind: 'evolve' }])] },
  },
  async (t) => {
    await t.step('Cast a 2/2. The 1/1 has evolve', () => t.cast('Squire'));
    await t.step('Evolve triggers as the 2/2 enters', () => t.pass());
    await t.step('The Newt gets a +1/+1 counter', () => t.resolve());
    await t.shows(t.my('Young Newt'), '2/2');
  },
);

film(
  {
    rule: '702.101',
    title: 'Extort',
    caption: 'Pay {W/B} with each spell, and each opponent loses 1 life that you gain.',
    me: { hand: ['shuffler'], battlefield: ['levier', 'swamp'] },
  },
  async (t) => {
    await t.step('Cast any spell. The Levier has extort', () => t.cast('Shuffler'));
    await t.step('Extort triggers and asks for its cost', () => t.until('payUnless'));
    await t.step('Pay {W/B} with the Swamp', async () => {
      await t.press(/^(Yes|Pay)/);
      await t.pay();
    });
    await t.step('1 life goes from Seat 2 to Seat 1, and the spell gives 1', () => t.resolve());
    await t.lives(22, 19);
  },
);

film(
  {
    rule: '702.102',
    title: 'Fuse',
    caption: 'Both halves of a split card are cast as one spell.',
    me: { hand: ['ebb'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Click the split card. Its halves give 3 and 5 life', () => t.cast('Ebb'));
    await t.step('Choose both halves', async () => {
      await t.choose(/Fuse/i);
      await t.confirm();
    });
    await t.step('Pay {G}{G}', () => t.pay());
    await t.step('Both halves resolve: 8 life', () => t.resolve());
    await t.lives(28, 20);
  },
);

film(
  {
    rule: '702.103',
    title: 'Bestow',
    caption: 'The creature card is cast as an Aura, and is a creature again when it falls off.',
    me: {
      hand: ['emissary', 'quell'],
      battlefield: ['forest', 'forest', 'forest'],
      tokens: [token('Plain Elf', 1, 1)],
    },
  },
  async (t) => {
    await t.step('Cast a 3/3 with bestow {2}{G}', () => t.cast('Emissary'));
    await t.step('Choose bestow', async () => {
      await t.choose(/Bestow/);
      await t.confirm();
    });
    await t.step('Pick the Elf and pay', async () => {
      await t.my('Plain Elf').click();
      await t.pay();
    });
    await t.step('It is an Aura now, and the Elf gets +3/+3', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '4/4');
    await t.step('Destroy the Elf', async () => {
      await t.cast('Quell');
      await t.my('Plain Elf').click();
    });
    await t.step('The Aura stays, as a 3/3 creature', () => t.resolve());
    await t.shows(t.my('Plain Elf'), null);
    await t.shows(t.my('Synthetic Emissary'), '3/3');
  },
);

film(
  {
    rule: '702.104',
    title: 'Tribute',
    caption: 'An opponent puts the counters on the creature, or its other effect happens.',
    me: { hand: ['tributary'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a 2/2 with tribute 2', async () => {
      await t.cast('Tributary');
      await t.pay();
    });
    await t.step('Seat 2 decides about two +1/+1 counters', async () => {
      await t.until('chooseOptional');
      await t.see(t.opp);
    });
    await t.step('Seat 2 says no', () => t.press('No'));
    await t.see(t.me);
    await t.step('The tribute was not paid, so Seat 1 gains 12 life', () => t.resolve());
    await t.lives(32, 20);
    await t.shows(t.my('Synthetic Tributary'), '2/2');
  },
);

film(
  {
    rule: '702.107',
    title: 'Outlast',
    caption: 'Tap the creature and pay for a +1/+1 counter.',
    me: { battlefield: ['veteran', 'forest'] },
    before: (t) => t.nextTurn('preCombatMain'),
  },
  async (t) => {
    await t.step('Click the 1/1 with outlast {G}', () => t.my('Synthetic Veteran').click());
    await t.step('Pay {G}. The creature is tapped', () => t.pay());
    await t.step('It gets a +1/+1 counter', () => t.resolve());
    await t.shows(t.my('Synthetic Veteran'), '2/2');
  },
);

film(
  {
    rule: '702.108',
    title: 'Prowess',
    caption: 'It gets +1/+1 until end of turn with each noncreature spell you cast.',
    me: {
      hand: ['shuffler', 'shuffler'],
      tokens: [token('Quiet Monk', 2, 2, [{ kind: 'prowess' }])],
    },
  },
  async (t) => {
    await t.step('Cast a noncreature spell. The Monk has prowess', () => t.cast('Shuffler'));
    await t.step('Prowess resolves before the spell: the Monk is a 3/3', () => t.pass());
    await t.shows(t.my('Quiet Monk'), '3/3');
    await t.step('The spell resolves', () => t.resolve());
    await t.step('Cast a second one', () => t.cast('Shuffler'));
    await t.step('The Monk is a 4/4 until end of turn', () => t.resolve());
    await t.shows(t.my('Quiet Monk'), '4/4');
  },
);

film(
  {
    rule: '702.109',
    title: 'Dash',
    caption: 'A cheaper cost gives haste, and the creature returns to the hand.',
    me: { hand: ['sprinter'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {3}{G} creature with dash {1}{G}', () => t.cast('Sprinter'));
    await t.step('Choose dash and pay', async () => {
      await t.choose(/Dash/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters with haste', () => t.resolve());
    await t.step('It attacks at once', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Synthetic Sprinter');
    });
    await t.step('It deals 4 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 16);
    await t.step('At the end step it returns to the hand', async () => {
      await t.untilStep('endStep');
      await t.resolve();
    });
    await t.shows(t.my('Synthetic Sprinter'), null);
    await t.step('It can be cast again', () => t.pointToHand());
    await expect(t.handCard('Sprinter')).toBeVisible();
  },
);

film(
  {
    rule: '702.110',
    title: 'Exploit',
    caption: 'As it enters, you may sacrifice a creature.',
    me: { hand: ['gravehand'], battlefield: ['forest'], tokens: [goat] },
  },
  async (t) => {
    await t.step('Cast a creature with exploit', async () => {
      await t.cast('Gravehand');
      await t.pay();
    });
    await t.step('Its trigger asks for a creature', () => t.until('choosePermanent'));
    await t.step('Sacrifice the Goat', () => t.my('Small Goat').click());
    await t.shows(t.my('Small Goat'), null);
    await t.step('The Gravehand stays');
    await t.shows(t.my('Synthetic Gravehand'), '2/1');
  },
);

film(
  {
    rule: '702.112',
    title: 'Renown',
    caption: 'Its first combat damage to a player gives it counters and makes it renowned.',
    me: { hand: ['upstart'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a 2/2 with haste and renown 2', async () => {
      await t.cast('Upstart');
      await t.pay();
      await t.resolve();
    });
    await t.step('Attack with it', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Synthetic Upstart');
    });
    await t.step('Its damage triggers renown', () => t.untilStep('postCombatMain'));
    await t.step('It is a renowned 4/4', () => t.my('Synthetic Upstart').hover());
    await t.shows(t.my('Synthetic Upstart'), '4/4');
    await t.shows(t.my('Synthetic Upstart'), 'Renowned');
  },
);

film(
  {
    rule: '702.113',
    title: 'Awaken',
    caption: 'For a higher cost, the spell also makes a land a creature.',
    me: { hand: ['groundswell'], battlefield: ['swamp', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with awaken 3', () => t.cast('Groundswell'));
    await t.step('Choose awaken for {1}{G}', async () => {
      await t.choose(/Awaken/);
      await t.confirm();
    });
    await t.step('Pick the Swamp', async () => {
      await t.asked('chooseTargets');
      await t.my('Synthetic Swamp').click();
      await t.pay();
    });
    await t.step('3 life, and the Swamp is a 3/3 creature with haste', () => t.resolve());
    await t.lives(23, 20);
    await t.shows(t.my('Synthetic Swamp'), '3/3');
  },
);

film(
  {
    rule: '702.114',
    title: 'Devoid',
    caption: 'A card with devoid is colorless, whatever its mana cost says.',
    me: { tokens: [token('Night Terror', 3, 3, ['fear'], { colors: ['black'] })] },
    opp: {
      battlefield: ['voidling'],
      tokens: [token('Black Ghoul', 1, 1, [], { colors: ['black'] })],
    },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Only black or artifact creatures can block the Terror with fear', () =>
      t.attack('Night Terror'),
    );
    await t.block('The Voidling costs {B} but has devoid, so only the Ghoul can block');
    await t.step('Seat 2 takes 3 damage', () => t.pass());
    await t.lives(20, 17);
  },
);

film(
  {
    rule: '702.115',
    title: 'Ingest',
    caption: 'Its combat damage to a player exiles the top card of the library.',
    me: { tokens: [token('Pale Leech', 2, 2, [{ kind: 'ingest' }])] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('The creature with ingest attacks', () => t.attack('Pale Leech'));
    await t.step('It deals 2 damage, and ingest triggers', () => t.untilStep('combatDamage'));
    await t.lives(20, 18);
    await t.step('The top card of Seat 2 is exiled', () => t.resolve());
    await t.step('A click on the exile pile shows it', () =>
      t.page.locator('.other-seats .exile-zone .pile').click(),
    );
    await expect(t.page.locator('.exile-list')).toBeVisible();
  },
);

test('702.116 Myriad', async ({ page }) => {
  const deck = 'Video 702.116 Myriad';
  await seedDeck(page.request, deck, `${FREE}\n20 Synthetic Forest`);
  await startSeatsGame(page, 3, deck);
  await keepEveryHand(page);
  const me = await page.evaluate(() => window.__currentView?.activePlayer ?? 0);
  const definition = {
    ...creature('Bold Captain', 3, ['haste']),
    abilities: [{ keywordWith: { kind: 'myriad' as const, quality: null, value: null, cost: [] } }],
  };
  await sendDecision(page, { action: 'createTokens', seat: me, definition, qty: '1' }, true);
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await switchPov(page, me.toString());
  const t = new Table(page, me, (me + 1) % 3);
  await video(
    page,
    {
      rule: '702.116',
      title: 'Myriad',
      caption: 'The creature attacks one opponent, and a copy attacks each other opponent.',
    },
    async (step, skip) => {
      t.step = step;
      t.skip = skip;
      await step('Three players. Pick the creature with myriad', () =>
        t.my('Bold Captain').click(),
      );
      await step('Pick the opponent to attack', async () => {
        await page
          .getByRole('button', { name: /^Seat \d information$/ })
          .first()
          .click();
        await t.press('Attack (1)');
      });
      await step('Myriad triggers and asks for the copy', () => t.until('chooseOptional'));
      await step('The copy attacks the other opponent', () => t.press(/^(Yes|Create)/));
      await expect(
        page.getByRole('button', { name: /Bold Captain, tapped, attacking/ }),
      ).toHaveCount(2);
      await step('Each opponent takes 3 damage, and the copy is exiled', () =>
        t.untilStep('postCombatMain'),
      );
      await t.shows(page.getByRole('button', { name: /Bold Captain, tapped/ }), '');
    },
  );
});

film(
  {
    rule: '702.117',
    title: 'Surge',
    caption: 'The spell costs less when you cast another spell this turn.',
    me: { hand: ['shuffler', 'onrush'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast another spell first', async () => {
      await t.cast('Shuffler');
      await t.resolve();
    });
    await t.step('Now cast a {3}{G} spell with surge {G}', () => t.cast('Onrush'));
    await t.step('Choose surge', async () => {
      await t.choose(/Surge/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It gives 4 life for one mana', () => t.resolve());
    await t.lives(25, 20);
  },
);

film(
  {
    rule: '702.119',
    title: 'Emerge',
    caption: 'Sacrifice a creature, and its mana value is taken off the cost.',
    me: { hand: ['emergent'], battlefield: ['sprinter', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {6}{G} creature with emerge {3}{G}', () => t.cast('Emergent'));
    await t.step('Choose emerge', async () => {
      await t.choose(/- Emerge/);
      await t.confirm();
    });
    await t.step('Sacrifice the Sprinter, which has mana value 4', async () => {
      await t.asked('choosePermanent');
      await t.my('Synthetic Sprinter').click();
    });
    await t.step('Only {G} is left to pay', () => t.pay());
    await t.step('The 6/6 enters', () => t.resolve());
    await t.shows(t.my('Synthetic Emergent'), '6/6');
    await t.shows(t.my('Synthetic Sprinter'), null);
  },
);

film(
  {
    rule: '702.120',
    title: 'Escalate',
    caption: 'Pay the escalate cost for each mode after the first.',
    me: { hand: ['barrage'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with three modes and escalate {1}', () => t.cast('Barrage'));
    await t.step('Choose two modes: 3 life and 7 life', async () => {
      await t.asked('chooseModes');
      await t.dialog().getByRole('checkbox').nth(0).click();
      await t.dialog().getByRole('checkbox').nth(2).click();
    });
    await t.step('Pay {G} and {1} for the second mode', async () => {
      await t.confirm();
      await t.pay();
    });
    await t.step('Both modes happen: 10 life', () => t.resolve());
    await t.lives(30, 20);
  },
);
