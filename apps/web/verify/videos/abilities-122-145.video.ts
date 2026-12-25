import { expect, test } from '../../e2e/fixtures';
import { life, seatHeader } from '../../e2e/table_helpers';
import { counted, film, token } from './play';

test.describe.configure({ timeout: 180_000 });

const elf = token('Plain Elf', 1, 1);
const goat = token('Small Goat', 1, 1);

film(
  {
    rule: '702.122',
    title: 'Crew',
    caption: 'Tap creatures with enough power, and the Vehicle is a creature for the turn.',
    me: { battlefield: ['hauler'], tokens: [elf, token('Plain Ogre', 2, 2)] },
    before: (t) => t.nextTurn('preCombatMain'),
  },
  async (t) => {
    await t.step('Click the Vehicle with crew 3', () => t.my('Synthetic Hauler').click());
    await t.step('Tap creatures with a total power of 3', async () => {
      await t.my('Plain Elf').click();
      await t.my('Plain Ogre').click();
    });
    await t.step('Crew it', () => t.press(/^Crew$/));
    await t.step('It is a 6/6 creature until end of turn', () => t.resolve());
    await t.step('Attack with it', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Synthetic Hauler');
    });
    await t.step('It deals 6 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 14);
  },
);

film(
  {
    rule: '702.123',
    title: 'Fabricate',
    caption: 'It enters with +1/+1 counters, or makes 1/1 Servos.',
    me: { hand: ['assembler'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a creature with fabricate 2', async () => {
      await t.cast('Assembler');
      await t.pay();
    });
    await t.step('It asks for counters or Servos', () => t.until('chooseEffectOption'));
    await t.step('Choose the Servos', () => t.choose(/Servo/));
    await t.step('Two 1/1 Servos enter');
    await t.shows(t.my('Servo'), '1/1');
  },
);

film(
  {
    rule: '702.124',
    title: 'Partner with',
    caption: 'As one partner enters, a player finds the other in the library.',
    me: { hand: ['ada'], battlefield: ['forest'], rest: ['ben'] },
  },
  async (t) => {
    await t.step('Cast Ada, who has "Partner with Ben"', async () => {
      await t.cast('Confidant Ada');
      await t.pay();
    });
    await t.step('Her trigger targets a player', () => t.until('chooseTargets'));
    await t.step('Pick Seat 1', () => t.clickMyself());
    await t.step('The library opens', () => t.until('chooseLibraryCards'));
    await t.step('Take Ben', async () => {
      await t.choose(/Synthetic Confidant Ben/);
      await t.confirm();
    });
    await t.step('Ben is in the hand', () => t.pointToHand());
    await expect(t.handCard('Confidant Ben')).toBeVisible();
  },
);

film(
  {
    rule: '702.125',
    title: 'Undaunted',
    caption: 'The spell costs {1} less for each opponent.',
    seats: 3,
    me: { hand: ['warcry'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {3}{G} spell with undaunted. Seat 1 has two opponents', () =>
      t.cast('Warcry'),
    );
    await t.step('It costs {1}{G}, which two lands pay', () => t.pay());
    await t.step('It resolves: 6 life', () => t.resolve());
    await t.lives(26, 20);
  },
);

film(
  {
    rule: '702.126',
    title: 'Improvise',
    caption: 'Tap artifacts to help pay for the spell.',
    me: { hand: ['gadgetry'], battlefield: ['cog', 'blade', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {3} spell with improvise, with one land', () => t.cast('Gadgetry'));
    await t.step('Tap an artifact for {1}', () => t.my('Synthetic Cog').click());
    await t.step('Tap another one', () => t.my('Synthetic Blade').click());
    await t.step('The land pays the rest', () => t.pay());
    await t.step('It resolves: 11 life', () => t.resolve());
    await t.lives(31, 20);
  },
);

film(
  {
    rule: '702.127',
    title: 'Aftermath',
    caption: 'The second half of the card is cast from the graveyard, and then exiled.',
    me: { hand: ['sowing'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast the first half from the hand: 18 life', async () => {
      await t.cast('Sowing');
      await t.pay();
      await t.resolve();
    });
    await t.lives(38, 20);
    await t.step('The half with aftermath can be cast from the graveyard', () =>
      t.castFromOutside('Sowing'),
    );
    await t.step('Pay {G}', () => t.pay());
    await t.step('It gives 19 life, and the card is exiled', () => t.resolve());
    await t.lives(57, 20);
  },
);

film(
  {
    rule: '702.128',
    title: 'Embalm',
    caption: 'Exile the card from the graveyard for a token copy that is a white Zombie.',
    me: { graveyard: ['anointed'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('A card with embalm {G} is in the graveyard. Click it', () =>
      t.castFromOutside('Anointed'),
    );
    await t.step('Pay {G}, and the card is exiled', () => t.pay());
    await t.step('A token copy of the 2/2 enters', () => t.resolve());
    await t.shows(t.my('Synthetic Anointed'), '2/2');
    await t.step('The token is white, and a Zombie', () => t.my('Synthetic Anointed').hover());
  },
);

film(
  {
    rule: '702.129',
    title: 'Eternalize',
    caption: 'Exile the card from the graveyard for a token copy that is a black 4/4 Zombie.',
    me: { graveyard: ['evermore'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('A 1/2 with eternalize {G} is in the graveyard. Click it', () =>
      t.castFromOutside('Evermore'),
    );
    await t.step('Pay {G}, and the card is exiled', () => t.pay());
    await t.step('The token copy is a 4/4', () => t.resolve());
    await t.shows(t.my('Synthetic Evermore'), '4/4');
    await t.step('It is black, and a Zombie', () => t.my('Synthetic Evermore').hover());
  },
);

film(
  {
    rule: '702.131',
    title: 'Ascend',
    caption: "With ten permanents, you have the city's blessing for the rest of the game.",
    me: {
      hand: ['squire'],
      battlefield: ['cityfolk'],
      tokens: Array.from({ length: 8 }, () => elf),
    },
  },
  async (t) => {
    await t.step('Seat 1 has nine permanents. The Cityfolk has ascend', () =>
      t.my('Synthetic Cityfolk').hover(),
    );
    await t.step('Cast a tenth one', () => t.cast('Squire'));
    await t.step("Seat 1 gets the city's blessing", () => t.resolve());
    await expect(seatHeader(t.page, t.me).first()).toContainText(/blessing/i);
  },
);

film(
  {
    rule: '702.132',
    title: 'Assist',
    caption: 'Another player may help pay the generic mana of the spell.',
    seats: 3,
    me: { hand: ['barnraising'], battlefield: ['forest', 'forest'] },
    opp: { battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Cast a {4} spell with assist, with two lands', () => t.cast('Barnraising'));
    await t.step('Ask Seat 2 for help', async () => {
      await t.asked('choosePlayer');
      await t.clickOpponent();
    });
    await t.step('Seat 2 chooses how much to pay', () => t.until('chooseX'));
    await t.step('It pays {2}', async () => {
      await t.dialog().getByRole('textbox').fill('2');
      await t.confirm();
    });
    await t.see(t.me);
    await t.step('Seat 1 pays the other {2}', () => t.pay());
    await t.step('The spell resolves: 17 life', () => t.resolve());
    await t.lives(37, 20);
  },
);

film(
  {
    rule: '702.133',
    title: 'Jump-start',
    caption: 'Cast it from the graveyard by discarding a card too.',
    me: { hand: ['forest', 'cog'], battlefield: ['forest'], graveyard: ['vaultLeap'] },
  },
  async (t) => {
    await t.step('A spell with jump-start is in the graveyard. Click it', () =>
      t.castFromOutside('Vault Leap'),
    );
    await t.step('Discard a card and pay {G}', async () => {
      await t.asked('chooseHandCards');
      await t.pickInHand('Forest');
      await t.press(/^Discard/);
      await t.pay();
    });
    await t.step('It gives 12 life, and is exiled', () => t.resolve());
    await t.lives(32, 20);
  },
);

film(
  {
    rule: '702.134',
    title: 'Mentor',
    caption: 'When it attacks, it puts a +1/+1 counter on a smaller attacker.',
    me: { tokens: [token('Old Drillmaster', 3, 3, [{ kind: 'mentor' }]), elf, goat] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('The 3/3 with mentor attacks with two 1/1 creatures', () =>
      t.attack('Old Drillmaster', 'Plain Elf', 'Small Goat'),
    );
    await t.step('Mentor targets an attacker with less power: pick the Elf', async () => {
      await t.asked('chooseTargets');
      await t.my('Plain Elf').click();
    });
    await t.step('The Elf gets a +1/+1 counter', () => t.resolve());
    await t.shows(t.my('Plain Elf'), '2/2');
    await t.step('They deal 6 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 14);
  },
);

film(
  {
    rule: '702.135',
    title: 'Afterlife',
    caption: 'When it dies, it leaves 1/1 Spirits with flying.',
    me: { hand: ['quell'], tokens: [token('Old Monk', 2, 2, [counted('afterlife', 2)])] },
  },
  async (t) => {
    await t.step('Destroy the Monk, which has afterlife 2', async () => {
      await t.cast('Quell');
      await t.my('Old Monk').click();
    });
    await t.step('It dies, and afterlife triggers', () => t.pass());
    await t.step('Two 1/1 Spirits with flying enter', () => t.resolve());
    await t.shows(t.my('Old Monk'), null);
    await t.shows(t.my('Spirit'), '1/1');
  },
);

film(
  {
    rule: '702.136',
    title: 'Riot',
    caption: 'It enters with a +1/+1 counter or with haste.',
    me: { hand: ['reveler'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a 2/2 with riot', async () => {
      await t.cast('Reveler');
      await t.pay();
    });
    await t.step('It asks for a counter or haste', () => t.until('chooseEffectOption'));
    await t.step('Choose haste', () => t.choose(/haste/i));
    await t.step('It can attack at once', async () => {
      await t.untilStep('declareAttackers');
      await t.attack('Synthetic Reveler');
    });
    await t.step('It deals 2 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 18);
  },
);

film(
  {
    rule: '702.137',
    title: 'Spectacle',
    caption: 'The spell has another cost when an opponent lost life this turn.',
    me: { hand: ['zap', 'showstopper'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Deal 2 damage to Seat 2 first', async () => {
      await t.cast('Zap');
      await t.clickOpponent();
      await t.resolve();
    });
    await t.step('Now cast a {4} spell with spectacle {G}', () => t.cast('Showstopper'));
    await t.step('Choose spectacle and pay {G}', async () => {
      await t.choose(/Spectacle/);
      await t.confirm();
      await t.pay();
    });
    await t.step('It gives 15 life for one mana', () => t.resolve());
    await t.lives(36, 18);
  },
);

film(
  {
    rule: '702.138',
    title: 'Escape',
    caption: 'Cast it from the graveyard by exiling other cards there.',
    me: { graveyard: ['fugitive', 'cog', 'cog', 'cog'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('A 1/1 with escape is in the graveyard. Click it', () =>
      t.castFromOutside('Fugitive'),
    );
    await t.step('Exile two other cards', async () => {
      const cards = t.dialog().locator('button:has(img)');
      for (let i = 0; i < 2; i++) await cards.nth(i).click();
      await t.confirm();
    });
    await t.step('Pay {G}', () => t.pay());
    await t.step('It escapes with four +1/+1 counters', () => t.resolve());
    await t.shows(t.my('Synthetic Fugitive'), '5/5');
  },
);

film(
  {
    rule: '702.139',
    title: 'Companion',
    caption: 'The companion waits outside the game, and goes to the hand for {3}.',
    me: {
      battlefield: ['forest', 'forest', 'forest', 'forest'],
      deck: '\nCompanion\n1 Synthetic Tagalong',
    },
  },
  async (t) => {
    await t.step('The companion shows next to the hand', () => t.pointToOutside());
    await t.step('Pay {3} to take it', async () => {
      await t.castFromOutside('Tagalong');
      await t.pay();
    });
    await t.step('It is in the hand. Cast it', async () => {
      await t.cast('Tagalong');
      await t.pay();
    });
    await t.step('The 2/2 enters', () => t.resolve());
    await t.shows(t.my('Synthetic Tagalong'), '2/2');
  },
);

film(
  {
    rule: '702.140',
    title: 'Mutate',
    caption: 'The spell merges with a creature, which gets its abilities or its looks.',
    me: { hand: ['mutant'], battlefield: ['gnawer'] },
  },
  async (t) => {
    await t.step('Cast a 5/5 with mutate {0}', () => t.cast('Mutant'));
    await t.step('Choose mutate', async () => {
      await t.choose(/\(Mutate\)/);
      await t.confirm();
    });
    await t.step('Pick the creature to merge with', () => t.my('Synthetic Gnawer').click());
    await t.step('As it resolves, it goes over or under', () =>
      t.passUntilShown(t.page.getByRole('dialog', { name: /Merge/ })),
    );
    await t.step('Put it on top', async () => {
      await t.choose(/over the creature|on top/);
      await t.confirm();
    });
    await t.step('They are one 5/5, and its trigger gives 2 life', () => t.resolve());
    await t.shows(t.my('Synthetic Mutant'), '5/5');
    await t.lives(22, 20);
  },
);

film(
  {
    rule: '702.141',
    title: 'Encore',
    caption: 'Exile the card from the graveyard for a token copy that attacks each opponent.',
    seats: 3,
    me: { graveyard: ['reverberant'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('A 2/2 with encore {G} is in the graveyard. Click it', () =>
      t.castFromOutside('Reverberant'),
    );
    await t.step('Pay {G}, and the card is exiled', () => t.pay());
    await t.step('One token copy enters for each opponent', () => t.resolve());
    await t.untilStep('declareAttackers');
    const copies = t.page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Reve' });
    await t.step('They have haste. The first one must attack Seat 2', async () => {
      await copies.nth(0).click();
      await t.clickOpponent();
    });
    await t.step('The other one must attack Seat 3', async () => {
      await copies.nth(1).click();
      await seatHeader(t.page, 2).first().click();
      await t.press('Attack (2)');
    });
    await t.step('Each opponent takes 2 damage', () => t.untilStep('postCombatMain'));
    await t.lives(20, 18);
    expect(await life(t.page, 2)).toContain('18');
    await t.step('At the end step they are sacrificed', async () => {
      await t.untilStep('endStep');
      await t.resolve();
    });
    await expect(copies).toHaveCount(0);
  },
);

film(
  {
    rule: '702.142',
    title: 'Boast',
    caption: 'The ability works once, in a turn in which the creature attacked.',
    me: { battlefield: ['skald'] },
    before: (t) => t.untilStep('declareAttackers'),
  },
  async (t) => {
    await t.step('Attack with the creature that has boast', () =>
      t.attack('Synthetic Champion Skald'),
    );
    await t.step('Now its boast ability can be used. Click it', () =>
      t.my('Synthetic Champion Skald').click(),
    );
    await t.step('It gives 14 life', () => t.resolve());
    await t.lives(34, 20);
    await t.step('It deals 3 damage too', () => t.untilStep('postCombatMain'));
    await t.lives(34, 17);
  },
);

film(
  {
    rule: '702.143',
    title: 'Foretell',
    caption: 'Exile the card face down for {2}, and cast it for less on a later turn.',
    me: { hand: ['augury'], battlefield: ['forest', 'forest'] },
  },
  async (t) => {
    await t.step('Click a {4} card with foretell {G}', () => t.cast('Augury'));
    await t.step('Foretell it for {2}', async () => {
      const foretell = t.dialog().getByRole('button', { name: /Foretell/ });
      if (await foretell.isVisible()) await foretell.click();
      await t.pay();
    });
    await t.step('It waits face down in exile', () => t.pointToOutside());
    await t.nextTurn('preCombatMain');
    await t.step('On the next turn, cast it for {G}', async () => {
      await t.castFromOutside('Augury');
      await t.pay();
    });
    await t.step('It resolves: 13 life', () => t.resolve());
    await t.lives(33, 20);
  },
);

film(
  {
    rule: '702.144',
    title: 'Demonstrate',
    caption: 'Copy the spell, and an opponent of your choice copies it too.',
    seats: 3,
    me: { hand: ['objectLesson'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Cast a spell with demonstrate that gives 16 life', async () => {
      await t.cast('Object Lesson');
      await t.pay();
    });
    await t.step('Its trigger offers a copy', () => t.until('chooseOptional'));
    await t.step('Say yes', () => t.press(/^Yes/));
    await t.step('Pick Seat 2 to copy it too', async () => {
      await t.asked('choosePlayer');
      await t.clickOpponent();
    });
    await t.step('Seat 1 gains 16 life twice, and Seat 2 once', () => t.resolve());
    await t.lives(52, 36);
  },
);

film(
  {
    rule: '702.145',
    title: 'Daybound and nightbound',
    caption: 'The card shows its day face or its night face for the whole game.',
    me: { hand: ['nightfall', 'dayfall'], battlefield: ['shepherd'] },
  },
  async (t) => {
    await t.step('It is day. The Shepherd has daybound', () => t.my('Synthetic Shepherd').hover());
    await t.step('Cast a spell that makes it night', () => t.cast('Nightfall'));
    await t.step('The Shepherd turns over', () => t.resolve());
    await t.step('Cast a spell that makes it day', () => t.cast('Dayfall'));
    await t.step('The Ravager has nightbound and turns back', () => t.resolve());
    await t.shows(t.my('Synthetic Shepherd'), '');
  },
);
