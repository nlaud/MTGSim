import { test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

const elf = token('Plain Elf', 1, 1);
const ogre = token('Plain Ogre', 3, 3);

film(
  {
    rule: '702.171',
    title: 'Saddle',
    caption: 'Tap other creatures to saddle the Mount until end of turn.',
    me: { battlefield: ['palfrey'], tokens: [ogre] },
    before: (t) => t.nextTurn('preCombatMain'),
  },
  async (t) => {
    await t.step('Click the Mount with saddle 2', () => t.my('Synthetic Palfrey').click());
    await t.step('Tap creatures with total power 2 or more', async () => {
      await t.asked('chooseCrew');
      await t.my('Plain Ogre').click();
      await t.press(/^Saddle$/);
    });
    await t.step('The Mount is saddled', () => t.resolve());
    await t.untilStep('declareAttackers');
    await t.step('Attack with it', () => t.attack('Synthetic Palfrey'));
    await t.step('It attacks while saddled: you gain 3 life', () => t.resolve());
    await t.lives(23, 20);
  },
);

film(
  {
    rule: '702.172',
    title: 'Spree',
    caption: 'Choose one or more modes, and pay the cost of each.',
    me: { hand: ['rampage'], battlefield: ['forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with spree', () => t.cast('Rampage'));
    await t.step('Choose 3 damage for {1}, and 5 life for {G}', async () => {
      await t.choose(/3 damage/);
      await t.choose(/5 life/);
      await t.confirm();
    });
    await t.step('Target Seat 2, and pay {G} + {1} + {G}', async () => {
      await t.asked('chooseTargets');
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Both modes happen', () => t.resolve());
    await t.lives(25, 17);
  },
);

film(
  {
    rule: '702.173',
    title: 'Freerunning',
    caption: 'It costs less after an Assassin dealt combat damage to a player.',
    me: {
      hand: ['stalker'],
      battlefield: ['forest'],
      tokens: [token('Quiet Agent', 2, 2, [], { subtypes: ['Assassin'] })],
    },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with an Assassin', () => t.attack('Quiet Agent'));
    await t.untilStep('declareBlockers');
    await t.step('It deals 2 damage to Seat 2', () => t.pass());
    await t.lives(20, 18);
    await t.untilStep('postCombatMain');
    await t.step('Cast a {4}{G} creature for its freerunning cost {G}', async () => {
      await t.cast('Stalker');
      await t.choose(/Freerunning/);
      await t.confirm();
      await t.pay();
    });
    await t.step('The 3/3 enters for one mana', () => t.resolve());
    await t.shows(t.my('Synthetic Stalker'), '3/3');
  },
);

film(
  {
    rule: '702.174',
    title: 'Gift',
    caption: 'Promise an opponent a gift, and the spell does more.',
    me: { hand: ['present'] },
    seats: 3,
  },
  async (t) => {
    const seat = t.page.locator('.seat[data-seat="2"]');
    await t.step('Cast a spell with "Gift a tapped Fish"', () => t.cast('Present'));
    await t.step('Promise the gift', async () => {
      await t.dialog().getByRole('checkbox').click();
      await t.confirm();
    });
    await t.step('Click the opponent who gets it', async () => {
      await t.asked('choosePlayer');
      await seat.locator('.target-legal').first().click();
    });
    await t.step('Seat 3 gets a tapped Fish, and you gain 7 life', () => t.resolve());
    await t.lives(27, 20);
    await t.shows(seat.locator('.bf-tile', { hasText: 'Fish' }), '1/1');
  },
);

film(
  {
    rule: '702.175',
    title: 'Offspring',
    caption: 'Pay more, and a 1/1 copy of the creature enters too.',
    me: { hand: ['nestling'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {G} 3/4 with offspring {G}', () => t.cast('Nestling'));
    await t.step('Choose offspring and pay {G}{G}', async () => {
      await t.dialog().getByRole('checkbox').click();
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters, and offspring triggers', () => t.pass());
    await t.step('A 1/1 token copy of it enters', () => t.settleTriggers());
    await t.shows(t.my('Synthetic Nestling').filter({ hasText: '3/4' }), '3/4');
    await t.shows(t.my('1/1'), 'Synthetic Nestling');
  },
);

film(
  {
    rule: '702.176',
    title: 'Impending',
    caption: 'Cast it for less. It is no creature until its time counters are gone.',
    me: { hand: ['harbinger'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a {5}{G} 6/5 for "Impending 2 - {G}"', async () => {
      await t.cast('Harbinger');
      await t.choose(/Impending/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters as an enchantment with two time counters', () => t.resolve());
    await t.untilStep('endStep');
    await t.step('Your end step removes a counter', () => t.resolve());
    await t.nextTurn('endStep');
    await t.step('Your next end step removes the last one', () => t.resolve());
    await t.step('Now it is a 6/5 creature');
    await t.shows(t.my('Synthetic Harbinger'), '6/5');
  },
);

film(
  {
    rule: '702.177',
    title: 'Exhaust',
    caption: 'An exhaust ability can be activated only once.',
    me: { battlefield: ['tinkerer', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Activate "Exhaust - {G}: Put a +1/+1 counter on it"', async () => {
      await t.my('Synthetic Tinkerer').click();
      await t.pay();
    });
    await t.step('The 2/2 is a 3/3', () => t.resolve());
    await t.shows(t.my('Synthetic Tinkerer'), '3/3');
    await t.step('It no longer glows: the ability is used up', () =>
      t.my('Synthetic Tinkerer').hover(),
    );
  },
);

film(
  {
    rule: '702.178',
    title: 'Max speed',
    caption: 'The ability works while its controller has speed 4.',
    me: { battlefield: ['racer'] },
    before: async (t) => {
      for (let turn = 0; turn < 2; turn++) {
        await t.nextTurn('declareAttackers');
        await t.attack('Synthetic Racer');
        await t.untilStep('postCombatMain');
      }
      await t.nextTurn('declareAttackers');
    },
  },
  async (t) => {
    const speed = t.page.locator('.seat-tag.speed');
    await t.shows(speed, 'Speed 3');
    await t.step('Seat 1 has speed 3, and the Racer is a 2/2', () => speed.hover());
    await t.step('Attack with it', () => t.attack('Synthetic Racer'));
    await t.untilStep('declareBlockers');
    await t.step('Seat 2 loses life, so the speed goes up', () => t.pass());
    await t.step('Speed 4 is max speed: the Racer is a 3/4 with menace', () => t.resolve());
    await t.shows(speed, 'Max speed');
    await t.shows(t.my('Synthetic Racer'), '3/4');
    await t.step('The speed shows next to the life total', () => speed.hover());
  },
);

film(
  {
    rule: '702.179',
    title: 'Start your engines!',
    caption: 'Your speed starts at 1, and goes up once in each of your turns.',
    me: { hand: ['racer'], tokens: [elf] },
  },
  async (t) => {
    const speed = t.page.locator('.seat-tag.speed');
    await t.step('Cast a creature with "Start your engines!"', () => t.cast('Racer'));
    await t.step('It enters, and Seat 1 has speed 1', async () => {
      await t.resolve();
      await speed.hover();
    });
    await t.shows(speed, 'Speed 1');
    await t.untilStep('declareAttackers');
    await t.step('Attack with the Elf', () => t.attack('Plain Elf'));
    await t.untilStep('declareBlockers');
    await t.step('Seat 2 loses life, and the speed trigger goes on the stack', () => t.pass());
    await t.step('Seat 1 has speed 2', async () => {
      await t.resolve();
      await speed.hover();
    });
    await t.shows(speed, 'Speed 2');
  },
);

film(
  {
    rule: '702.180',
    title: 'Harmonize',
    caption: 'Cast it from the graveyard, and tap a creature to pay a part.',
    me: { graveyard: ['reprise'], battlefield: ['forest', 'forest'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('A spell with harmonize {4}{G} is in the graveyard', () => t.pointToOutside());
    await t.step('Cast it from there', () => t.castFromOutside('Reprise'));
    await t.step('Tap the 3/3: the spell costs {3} less', async () => {
      await t.my('Plain Ogre').click();
      const tap = t.page.getByRole('button', { name: /^(Tap|Confirm|Harmonize)/ });
      if ((await tap.count()) > 0) await tap.first().click();
    });
    await t.step('Pay the other {1}{G}', () => t.pay());
    await t.step('You gain 3 life, and the card goes to exile', () => t.resolve());
    await t.lives(23, 20);
  },
);

film(
  {
    rule: '702.181',
    title: 'Mobilize',
    caption: 'Its attack brings Warriors that attack too, for one turn.',
    me: { battlefield: ['warlord'] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with a 2/3 that has mobilize 2', () => t.attack('Synthetic Warlord'));
    await t.step('Two 1/1 Warriors enter tapped and attacking', () => t.resolve());
    await t.untilStep('declareBlockers');
    await t.step('Seat 2 takes 2 + 1 + 1 damage', () => t.pass());
    await t.lives(20, 16);
    await t.untilStep('endStep');
    await t.step('At the end step, the Warriors are sacrificed', () => t.resolve());
    await t.shows(t.my('Warrior'), null);
  },
);

film(
  {
    rule: '702.182',
    title: 'Job select',
    caption: 'The Equipment enters with a 1/1 Hero that carries it.',
    me: { hand: ['halberd'] },
  },
  async (t) => {
    await t.step('Cast an Equipment with job select', () => t.cast('Halberd'));
    await t.step('It enters, and job select triggers', () => t.pass());
    await t.step('A Hero enters with the Equipment attached: 2/3', () => t.settleTriggers());
    await t.shows(t.my('Hero'), '2/3');
  },
);

film(
  {
    rule: '702.183',
    title: 'Tiered',
    caption: 'Choose one mode, and pay its extra cost.',
    me: { hand: ['ember'], battlefield: ['forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a tiered spell. The last mode costs too much', () => t.cast('Ember'));
    await t.step('Choose Flame: 4 damage for {2} more', async () => {
      await t.choose(/Flame/);
      await t.confirm();
    });
    await t.step('Target Seat 2 and pay', async () => {
      await t.asked('chooseTargets');
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Seat 2 takes 4 damage', () => t.resolve());
    await t.lives(20, 16);
  },
);

film(
  {
    rule: '702.184',
    title: 'Station',
    caption: 'Tap a creature to put charge counters equal to its power.',
    me: {
      battlefield: ['orbiter'],
      tokens: [ogre, token('Tall Giant', 4, 4)],
    },
  },
  async (t) => {
    await t.step('A Spacecraft that is a creature with 6 counters', () =>
      t.my('Synthetic Orbiter').hover(),
    );
    await t.step('Station it with the Ogre', async () => {
      await t.my('Synthetic Orbiter').click();
      await t.my('Plain Ogre').click();
      await confirmStation();
    });
    await t.step('It gets 3 charge counters', () => t.resolve());
    await t.step('Station it again, with the Giant', async () => {
      await t.my('Synthetic Orbiter').click();
      await t.my('Tall Giant').click();
      await confirmStation();
    });
    await t.step('With 7 counters it is a 5/5 creature with flying', () => t.resolve());
    await t.shows(t.my('Synthetic Orbiter'), '5/5');

    async function confirmStation() {
      const button = t.page.getByRole('button', { name: /^(Station|Tap|Confirm)/ });
      if ((await button.count()) > 0) await button.first().click();
    }
  },
);

film(
  {
    rule: '702.185',
    title: 'Warp',
    caption: 'Cast it for less for one turn, and again later from exile.',
    me: { hand: ['voyager'], battlefield: ['forest', 'forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {3}{G} 4/4 for its warp cost {G}', async () => {
      await t.cast('Voyager');
      await t.choose(/Warp/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It enters', () => t.resolve());
    await t.untilStep('endStep');
    await t.step('At the end step, it goes to exile', () => t.resolve());
    await t.shows(t.my('Synthetic Voyager'), null);
    await t.nextTurn('preCombatMain');
    await t.step('Next turn, cast it from exile for {3}{G}', async () => {
      await t.castFromOutside('Voyager');
      await t.pay();
    });
    await t.step('This time it stays', () => t.resolve());
    await t.shows(t.my('Synthetic Voyager'), '4/4');
  },
);

film(
  {
    rule: '702.186',
    title: 'Infinity',
    caption: 'The permanent has its infinity ability while it is harnessed.',
    me: { battlefield: ['keystone', 'forest'], tokens: [elf] },
  },
  async (t) => {
    await t.step('An artifact with an ability that does not work yet', () =>
      t.my('Synthetic Keystone').hover(),
    );
    await t.step('Pay {G} to harness it', async () => {
      await t.my('Synthetic Keystone').click();
      await t.pay();
    });
    await t.step('Now your creatures get +1/+1: the Elf is a 2/2', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '2/2');
  },
);

film(
  {
    rule: '702.187',
    title: 'Mayhem',
    caption: 'Cast it from the graveyard if you discarded it this turn.',
    me: { hand: ['fling', 'vandal', 'whelp'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast "Discard a card"', () => t.cast('Fling'));
    await t.step('Discard a {4}{G} creature with mayhem {G}', () => t.discard('Vandal'));
    await t.see(t.me);
    await t.step('Cast it from the graveyard for {G}', async () => {
      await t.castFromOutside('Vandal');
      await t.pay();
    });
    await t.step('The 3/3 enters', () => t.resolve());
    await t.shows(t.my('Synthetic Vandal'), '3/3');
  },
);

film(
  {
    rule: '702.188',
    title: 'Web-slinging',
    caption: 'Return a tapped creature to your hand, and cast it for less.',
    me: { hand: ['weaver'], battlefield: ['cub', 'mutt', 'forest'] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack, so the creatures are tapped', () =>
      t.attack('Synthetic Cub', 'Synthetic Mutt'),
    );
    await t.untilStep('declareBlockers');
    await t.step('They deal their damage', () => t.pass());
    await t.untilStep('postCombatMain');
    await t.step('Cast a {4}{G} creature with web-slinging {G}', async () => {
      await t.cast('Weaver');
      await t.choose(/Web-slinging/);
      await t.confirm();
    });
    await t.step('Return a tapped creature, and pay {G}', async () => {
      await t.asked('choosePermanent');
      await t.my('Synthetic Cub').click();
      await t.pay();
    });
    await t.step('The 3/3 enters', () => t.resolve());
    await t.shows(t.my('Synthetic Weaver'), '3/3');
    await t.step('The returned creature is in the hand', () => t.pointToHand());
  },
);

film(
  {
    rule: '702.189',
    title: 'Firebending',
    caption: 'Its attack adds red mana that lasts until end of combat.',
    me: { hand: ['firebolt'], battlefield: ['kindler'] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with a 2/3 that has firebending 2', () => t.attack('Synthetic Kindler'));
    await t.step('The trigger adds {R}{R}', () => t.resolve());
    await t.step('Cast a {R}{R} spell with it, without a land', async () => {
      await t.cast('Firebolt');
      await t.asked('chooseTargets');
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('Seat 2 takes 3 damage', () => t.resolve());
    await t.lives(21, 17);
  },
);

film(
  {
    rule: '702.190',
    title: 'Sneak',
    caption: 'Return an unblocked attacker, and cast it as an attacker.',
    me: { hand: ['shade'], battlefield: ['cub', 'mutt', 'forest'] },
    before: (t) => t.nextTurn('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with two creatures', () => t.attack('Synthetic Cub', 'Synthetic Mutt'));
    await t.untilStep('declareBlockers');
    await t.step('No blocks: cast a {4}{G} creature with sneak {G}', async () => {
      await t.asked('priority');
      await t.cast('Shade');
    });
    await t.step('Return an unblocked attacker, and pay {G}', async () => {
      await t.asked('choosePermanent');
      await t.my('Synthetic Cub').click();
      await t.pay();
    });
    await t.step('The 4/4 enters tapped and attacking', () => t.resolve());
    await t.step('Seat 2 takes 4 and 2 damage', () => t.pass());
    await t.lives(20, 14);
  },
);

film(
  {
    rule: '702.191',
    title: 'Increment',
    caption: 'It grows when you spend more mana on a spell than its power or toughness.',
    me: { hand: ['whelp'], battlefield: ['pupil', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('A 1/1 with increment', () => t.my('Synthetic Pupil').hover());
    await t.step('Cast another spell for two mana', async () => {
      await t.cast('Whelp');
      await t.pay();
    });
    await t.step('Two is more than one: a +1/+1 counter', () => t.pass());
    await t.shows(t.my('Synthetic Pupil'), '2/2');
    await t.step('Then the spell resolves', () => t.resolve());
  },
);

film(
  {
    rule: '702.192',
    title: 'Paradigm',
    caption: 'Cast it once, and copy it free in each of your main phases.',
    me: { hand: ['lesson'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a spell that deals 2 damage', async () => {
      await t.cast('Lesson');
      await t.asked('chooseTargets');
      await t.clickOpponent();
      await t.pay();
    });
    await t.step('It resolves and goes to exile', () => t.resolve());
    await t.lives(20, 18);
    await t.nextTurn('preCombatMain');
    await t.step('In your next main phase, paradigm triggers', () => t.until('chooseOptional'));
    await t.step('Cast the free copy', () => t.press(/^(Yes|Cast)/));
    await t.step('Target Seat 2 again', async () => {
      await t.asked('chooseTargets');
      await t.clickOpponent();
    });
    await t.step('Two more damage', () => t.resolve());
    await t.lives(20, 16);
  },
);

film(
  {
    rule: '702.193',
    title: 'Power-up',
    caption: 'Once only, and for less mana in the turn the creature enters.',
    me: { hand: ['titan'], battlefield: ['forest', 'forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {G} 2/2 with "Power-up - {2}{G}"', async () => {
      await t.cast('Titan');
      await t.pay();
    });
    await t.step('It enters', () => t.resolve());
    await t.step('It is new, so its own cost {G} comes off: pay {2}', async () => {
      await t.my('Synthetic Titan').click();
      await t.pay();
    });
    await t.step('Two +1/+1 counters: a 4/4', () => t.resolve());
    await t.shows(t.my('Synthetic Titan'), '4/4');
  },
);

film(
  {
    rule: '702.194',
    title: 'Teamwork',
    caption: 'Tap creatures as an additional cost, and the spell does more.',
    me: { hand: ['concert'], tokens: [ogre, elf] },
  },
  async (t) => {
    await t.step('Cast a spell with teamwork 3', () => t.cast('Concert'));
    await t.step('Choose to pay for teamwork', async () => {
      await t.dialog().getByRole('checkbox').click();
      await t.confirm();
    });
    await t.step('Tap creatures with total power 3 or more', async () => {
      await t.asked('chooseCrew');
      await t.my('Plain Ogre').click();
      await t.press(/^Teamwork$/);
    });
    await t.step('You gain 7 life instead of 2', () => t.resolve());
    await t.lives(27, 20);
  },
);

film(
  {
    rule: '702.195',
    title: 'Storied',
    caption: 'With three artifacts, Sagas or legendary permanents, your story begins.',
    me: { hand: ['cog'], battlefield: ['chronicler', 'cog'] },
  },
  async (t) => {
    await t.step('A legendary 1/1 with storied, and one artifact', () =>
      t.my('Synthetic Chronicler').hover(),
    );
    await t.step('Cast another artifact', () => t.cast('Cog'));
    await t.step('That makes three: you have an enduring story', async () => {
      await t.resolve();
      await t.page.locator('.seat-tag.enduring-story').hover();
    });
    await t.step('The creature gets +2/+2 from it, for the rest of the game');
    await t.shows(t.my('Synthetic Chronicler'), '3/3');
  },
);

film(
  {
    rule: '702.196',
    title: 'Beam me up',
    caption: 'Cast it from the graveyard while a creature returns to the hand.',
    me: { graveyard: ['orders'], battlefield: ['cub', 'mutt', 'forest'] },
  },
  async (t) => {
    await t.step('A {3}{G} spell with beam me up {G}', () => t.pointToOutside());
    await t.step('Cast it from the graveyard', () => t.castFromOutside('Orders'));
    await t.step('Pick the creature that returns, and pay {G}', async () => {
      await t.asked('choosePermanent');
      await t.my('Synthetic Cub').click();
      await t.pay();
    });
    await t.step('You gain 3 life, and the spell goes to exile', () => t.resolve());
    await t.lives(23, 20);
    await t.step('The creature is in the hand', () => t.pointToHand());
  },
);
