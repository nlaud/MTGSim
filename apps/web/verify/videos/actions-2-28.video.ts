import { expect, test } from '../../e2e/fixtures';
import { film, token } from './play';

test.describe.configure({ timeout: 180_000 });

// A free creature in the first hand keeps the game in the main phase until the board is ready.
const FREE = '20 Synthetic Squire';

const elf = token('Plain Elf', 1, 1);
const ogre = token('Plain Ogre', 3, 3);

film(
  {
    rule: '701.2',
    title: 'Activate',
    caption: 'Click a permanent to pay for its ability and put it on the stack.',
    me: { battlefield: ['charmed'] },
  },
  async (t) => {
    await t.step('This creature has the ability "{0}: gains flying"', () =>
      t.my('Emberling').click(),
    );
    await t.step('The ability is on the stack');
    await t.step('It resolves: the Emberling has flying', () => t.resolve());
    await expect(t.my('Emberling').locator('.kw-icon[data-keyword="flying"]')).toBeVisible();
  },
);

film(
  {
    rule: '701.3',
    title: 'Attach',
    caption: 'The Equipment leaves one creature and is attached to another.',
    me: { battlefield: ['blade'], tokens: [elf, ogre] },
    before: async (t) => {
      await t.my('Blade').click();
      await t.my('Plain Elf').click();
      await t.resolve();
    },
  },
  async (t) => {
    await t.step('The Blade is attached to the Elf', () =>
      t.page.locator('.bf-attach').first().click(),
    );
    await t.step('Attach it to the Ogre', () => t.my('Plain Ogre').click());
    await t.step('The Ogre gets +1/+1, and the Elf loses it', () => t.resolve());
    await t.shows(t.my('Plain Ogre'), '4/4');
  },
);

film(
  {
    rule: '701.4',
    title: 'Behold',
    caption: 'Choose a Wyrm on the table, or reveal one from the hand.',
    me: { hand: ['glimpse'], battlefield: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that may behold a Wyrm', () => t.cast('Glimpse'));
    await t.step('Target Seat 2', () => t.clickOpponent());
    await t.step('Behold the Wyrm on the table', () => t.my('Wyrm').click());
    await t.step('A Wyrm was beheld: Seat 1 also gains 3 life', () => t.resolve());
    await t.lives(23, 19);
  },
);

film(
  {
    rule: '701.5',
    title: 'Cast',
    caption: 'Click a card, choose its target and pay its cost.',
    me: { hand: ['flare'], battlefield: ['mountain'] },
  },
  async (t) => {
    await t.step('Click a card of the hand to cast it', () => t.cast('Flare'));
    await t.step('Choose the target', () => t.clickOpponent());
    await t.step('Pay {R}: the spell is on the stack', () => t.pay());
    await t.step('It resolves: 2 damage', () => t.resolve());
    await t.lives(20, 18);
  },
);

film(
  {
    rule: '701.6',
    title: 'Counter',
    caption: 'The countered spell goes to the graveyard and does nothing.',
    me: { hand: ['zap'] },
    opp: { hand: ['denial'] },
    before: (t) => t.takeFullControl(t.opp),
  },
  async (t) => {
    await t.step('Seat 1 casts a spell that deals 2 damage', async () => {
      await t.cast('Zap');
      await t.clickOpponent();
    });
    await t.step('Seat 1 passes, and Seat 2 answers', async () => {
      await t.pass();
      await t.see(t.opp);
      await t.cast('Denial');
    });
    await t.step('Seat 2 targets the spell on the stack', async () => {
      await t.page.locator('.stack-panel .stk', { hasText: 'Zap' }).last().click();
    });
    await t.step('The spell is countered, and no damage is dealt', () => t.resolve());
    await t.lives(20, 21);
  },
);

film(
  {
    rule: '701.7',
    title: 'Create',
    caption: 'A spell creates a creature token.',
    me: { hand: ['goblinMaker'] },
  },
  async (t) => {
    await t.step('Cast a spell that creates a 1/1 Goblin with haste', () => t.cast('Goblin Maker'));
    await t.step('The token enters the battlefield', () => t.resolve());
    await t.shows(t.my('Goblin'), '1/1');
  },
);

film(
  {
    rule: '701.8',
    title: 'Destroy',
    caption: 'The destroyed creature goes to the graveyard.',
    me: { hand: ['quell'] },
    opp: { battlefield: ['squire'] },
  },
  async (t) => {
    await t.step('Cast a spell that destroys a creature', () => t.cast('Quell'));
    await t.step('Pick the Squire', () => t.their('Squire').click());
    await t.step('It goes to the graveyard of Seat 2', () => t.resolve());
    await t.shows(t.their('Squire'), null);
  },
);

film(
  {
    rule: '701.9',
    title: 'Discard',
    caption: 'The player picks the card to discard from the hand.',
    me: { hand: ['discard', 'wyrm', 'squire'] },
  },
  async (t) => {
    await t.step('Cast a spell that makes a player discard', () => t.cast('Discard'));
    await t.step('Target yourself', () => t.clickMyself());
    await t.step('It resolves. Pick the card to discard', () => t.discard('Squire'));
    await t.step('It is in the graveyard');
  },
);

film(
  {
    rule: '701.10',
    title: 'Double',
    caption: 'The power and toughness of a creature are doubled.',
    me: { hand: ['bulk'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that doubles power and toughness', () => t.cast('Bulk'));
    await t.step('Pick the 3/3', () => t.my('Plain Ogre').click());
    await t.step('It is a 6/6 this turn', () => t.resolve());
    await t.shows(t.my('Plain Ogre'), '6/6');
  },
);

film(
  {
    rule: '701.11',
    title: 'Triple',
    caption: 'The power and toughness of a creature are tripled.',
    me: { hand: ['triple'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that triples power and toughness', () => t.cast('Tripler'));
    await t.step('Pick the 3/3', () => t.my('Plain Ogre').click());
    await t.step('It is a 9/9 this turn', () => t.resolve());
    await t.shows(t.my('Plain Ogre'), '9/9');
  },
);

film(
  {
    rule: '701.12',
    title: 'Exchange',
    caption: 'Two creatures swap their controllers.',
    me: { hand: ['swap'], tokens: [elf], deck: FREE },
    opp: { tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that exchanges two creatures', () => t.cast('Swap'));
    await t.step('Pick your Elf', () => t.my('Plain Elf').click());
    await t.step('Pick the Ogre of Seat 2', () => t.their('Plain Ogre').click());
    await t.step('Each player controls the other creature now', () => t.resolve());
    await t.shows(t.my('Plain Ogre'), '3/3');
    await t.shows(t.their('Plain Elf'), '1/1');
  },
);

film(
  {
    rule: '701.13',
    title: 'Exile',
    caption: 'The exiled card lies in the exile pile, which opens with a click.',
    me: { hand: ['banish'], deck: FREE },
    opp: { battlefield: ['squire'] },
  },
  async (t) => {
    await t.step('Cast a spell that exiles a creature', () => t.cast('Banish'));
    await t.step('Pick the Squire', () => t.their('Squire').click());
    await t.step('It goes to the exile pile of Seat 2', () => t.resolve());
    await t.step('A click on the pile lists its cards', () =>
      t.page.locator('.other-seats .exile-zone .pile').click(),
    );
    await expect(t.page.locator('.exile-list')).toContainText('Squire');
  },
);

film(
  {
    rule: '701.14',
    title: 'Fight',
    caption: 'Each creature deals damage equal to its power to the other.',
    me: { hand: ['brawl'], tokens: [ogre] },
    opp: { tokens: [token('Small Goat', 1, 1)] },
  },
  async (t) => {
    await t.step('Cast a fight spell', () => t.cast('Brawl'));
    await t.step('Pick your 3/3', () => t.my('Plain Ogre').click());
    await t.step('Pick the 1/1 of Seat 2', () => t.their('Small Goat').click());
    await t.step('They fight: the Goat dies, the Ogre has 1 damage', () => t.resolve());
    await t.shows(t.their('Small Goat'), null);
  },
);

film(
  {
    rule: '701.15',
    title: 'Goad',
    caption: 'The goaded creature attacks each combat if able.',
    me: { hand: ['taunt'] },
    opp: { tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that goads a creature', () => t.cast('Taunt'));
    await t.step('Pick the Ogre of Seat 2', () => t.their('Plain Ogre').click());
    await t.step('It has the badge "Goaded"', () => t.resolve());
    await expect(t.their('Plain Ogre').locator('.badge-goaded')).toBeVisible();
    await t.step('In the turn of Seat 2, it has to attack', async () => {
      await t.nextTurn('declareAttackers', t.opp);
      await t.see(t.opp);
    });
    await t.step('Seat 2 tries to attack with nothing', () => t.press('No attackers'));
    await t.step('The game refuses that: attack with the Ogre', () => t.attack('Plain Ogre'));
  },
);

film(
  {
    rule: '701.16',
    title: 'Investigate',
    caption: 'It makes a Clue, which is sacrificed for {2} to draw a card.',
    me: { hand: ['sleuth'], battlefield: ['forest', 'forest'], library: ['wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that investigates', () => t.cast('Sleuth'));
    await t.step('A Clue token enters', () => t.resolve());
    await t.step('Click the Clue and pay {2}', async () => {
      await t.my('Clue').click();
      await t.pay();
    });
    await t.step('The Clue is sacrificed, and Seat 1 draws a card', async () => {
      await t.resolve();
      await t.pointToHand();
    });
    await expect(t.handCard('Wyrm')).toBeVisible();
  },
);

film(
  {
    rule: '701.17',
    title: 'Mill',
    caption: 'Cards go from the top of the library to the graveyard.',
    me: { hand: ['mill'] },
  },
  async (t) => {
    await t.step('Cast a spell that mills three cards', () => t.cast('Mill'));
    await t.step('Target Seat 2', () => t.clickOpponent());
    await t.step('Three cards go to the graveyard of Seat 2', () => t.resolve());
  },
);

film(
  {
    rule: '701.18',
    title: 'Play',
    caption: 'A land is played from the hand without the stack.',
    me: { hand: ['forest', 'whelp'], battlefield: ['forest'] },
  },
  async (t) => {
    await t.step('Click a land of the hand to play it', () => t.cast('Forest'));
    await t.step('Now there is mana for the {1}{G} creature', () => t.cast('Whelp'));
    await t.step('Pay for it', () => t.pay());
    await t.step('It enters', () => t.resolve());
    await t.shows(t.my('Whelp'), '');
  },
);

film(
  {
    rule: '701.19',
    title: 'Regenerate',
    caption: 'The shield saves the creature from being destroyed once.',
    me: { hand: ['quell'], battlefield: ['troll'] },
  },
  async (t) => {
    await t.step('Click the Troll to regenerate it', () => t.my('Troll').click());
    await t.step('It has a regeneration shield', () => t.resolve());
    await t.step('Destroy the Troll', async () => {
      await t.cast('Quell');
      await t.my('Troll').click();
    });
    await t.step('The shield is used: the Troll is tapped and stays', () => t.resolve());
    await expect(t.my('Troll')).toHaveClass(/tapped/);
  },
);

film(
  {
    rule: '701.20',
    title: 'Reveal',
    caption: 'Every player sees the revealed cards.',
    me: { hand: ['reveal'] },
    opp: { hand: ['wyrm', 'squire'] },
  },
  async (t) => {
    await t.step('Cast a spell that reveals a hand', () => t.cast('Reveal'));
    await t.step('Target Seat 2', () => t.clickOpponent());
    await t.step('The hand of Seat 2 is revealed', () => t.resolve());
    await expect(t.page.getByRole('status', { name: 'Revealed cards' })).toContainText('Wyrm');
  },
);

film(
  {
    rule: '701.21',
    title: 'Sacrifice',
    caption: 'The player picks the creature on the table.',
    me: { hand: ['altar'], tokens: [elf, ogre], library: ['wyrm', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that costs a creature', () => t.cast('Altar'));
    await t.step('Pick the Elf', () => t.my('Plain Elf').click());
    await t.step('Sacrifice it', () => t.press('Sacrifice'));
    await t.step('The spell resolves: two cards', async () => {
      await t.resolve();
      await t.pointToHand();
    });
    await t.shows(t.my('Plain Elf'), null);
  },
);

film(
  {
    rule: '701.22',
    title: 'Scry',
    caption: 'Look at the top cards and put some on the bottom.',
    me: { hand: ['scryer'], library: ['forest', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell with scry 2', () => t.cast('Scryer'));
    await t.step('The top two cards show', () => t.until('arrangeLibraryTop'));
    await t.step('Drag the Forest to the bottom side', () => t.dragToOtherSide('Forest'));
    await expect(t.cardToArrange('Forest')).toHaveAttribute('aria-label', /, Bottom$/);
    await t.step('The Wyrm stays on top', () => t.confirm());
  },
);

film(
  {
    rule: '701.23',
    title: 'Search',
    caption: 'The library opens, and the player picks the cards.',
    me: { hand: ['searcher'], rest: ['forest', 'mountain', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell that finds up to four basic lands', () => t.cast('Searcher'));
    await t.step('The library opens', () => t.until('chooseLibraryCards'));
    await t.step('Pick a Forest and a Mountain', async () => {
      await t.choose(/Synthetic Forest/);
      await t.choose(/Synthetic Mountain/);
    });
    await t.step('They are revealed and go to the hand', async () => {
      await t.confirm();
      await t.pointToHand();
    });
    await expect(t.handCard('Mountain')).toBeVisible();
  },
);

film(
  {
    rule: '701.24',
    title: 'Shuffle',
    caption: 'The library is put in a random order.',
    me: { hand: ['riffle'] },
  },
  async (t) => {
    await t.step('Cast a spell that shuffles your library', () => t.cast('Riffle'));
    await t.step('The library is in a new random order. The spell also gives 1 life', () =>
      t.resolve(),
    );
    await t.lives(21, 20);
  },
);

film(
  {
    rule: '701.25',
    title: 'Surveil',
    caption: 'Look at the top cards and put some into the graveyard.',
    me: { hand: ['surveiler'], library: ['forest', 'wyrm'] },
  },
  async (t) => {
    await t.step('Cast a spell with surveil 2', () => t.cast('Surveiler'));
    await t.step('The top two cards show', () => t.until('arrangeLibraryTop'));
    await t.step('Drag the Forest to the graveyard side', () => t.dragToOtherSide('Forest'));
    await expect(t.cardToArrange('Forest')).toHaveAttribute('aria-label', /, Graveyard$/);
    await t.step('The Wyrm stays on top', () => t.confirm());
  },
);

film(
  {
    rule: '701.26',
    title: 'Tap and untap',
    caption: 'One spell taps a creature, and another card untaps it.',
    me: { hand: ['lull', 'restorer'], tokens: [ogre] },
  },
  async (t) => {
    await t.step('Cast a spell that taps a creature', () => t.cast('Lull'));
    await t.step('Pick the Ogre', () => t.my('Plain Ogre').click());
    await t.step('It is tapped', () => t.resolve());
    await expect(t.my('Plain Ogre')).toHaveClass(/tapped/);
    await t.step('Cast a creature that untaps a permanent', () => t.cast('Restorer'));
    await t.step('It enters, and its trigger asks for the target', () => t.until('chooseTargets'));
    await t.step('Pick the Ogre', () => t.my('Plain Ogre').click());
    await t.step('It is untapped again', () => t.resolve());
    await expect(t.my('Plain Ogre')).not.toHaveClass(/tapped/);
  },
);

film(
  {
    rule: '701.27',
    title: 'Transform',
    caption: 'A double-faced permanent turns to its other face and back.',
    me: { battlefield: ['dawn'] },
  },
  async (t) => {
    await t.step('Dawn has the ability "{0}: transform"', () => t.my('Dawn').click());
    await t.step('It turns to its other face: Dusk, a 4/4', () => t.resolve());
    await t.shows(t.my('Dusk'), '4/4');
  },
);

film(
  {
    rule: '701.28',
    title: 'Convert',
    caption: 'A spell turns a double-faced permanent to its other face.',
    me: { hand: ['shift'], battlefield: ['dawn'] },
  },
  async (t) => {
    await t.step('Cast a spell that converts a creature', () => t.cast('Shift'));
    await t.step('Pick Dawn, a 2/2', () => t.my('Dawn').click());
    await t.step('It is Dusk now, a 4/4', () => t.resolve());
    await t.shows(t.my('Dusk'), '4/4');
  },
);

film(
  {
    rule: '401.4',
    title: 'Any order',
    caption: 'Cards that go back on the library together are arranged with a drag.',
    me: { hand: ['shuffler'], library: ['forest', 'cub', 'wyrm'] },
  },
  async (t) => {
    await t.step('Look at the top six cards, and put them back in any order', () =>
      t.cast('Shuffler'),
    );
    await t.step('The leftmost card is the top of the library', () => t.until('arrangeLibraryTop'));
    await t.step('Drag the Wyrm to the top', () =>
      t.drag(t.cardToArrange('Wyrm').first(), t.cardToArrange('Forest').first()),
    );
    await expect(t.cardToArrange('Wyrm').first()).toHaveAttribute('aria-label', /, Top 1$/);
    await t.step('Put them back in this order', () => t.confirm());
    await t.step('This spell also offers a shuffle. Say no', async () => {
      await t.asked('chooseOptional');
      await t.press(/^No/);
    });
    await t.nextTurn('draw');
    await t.step('Next turn, you draw the Wyrm', () => t.pointToHand());
    await expect(t.handCard('Wyrm')).toBeVisible();
  },
);

film(
  {
    rule: '303.4f',
    title: 'Aura without a target',
    caption: 'An Aura from the library can go on a creature with shroud.',
    me: { hand: ['binder'], battlefield: ['recluse'], rest: ['rampart'] },
    opp: { tokens: [token('Plain Ox', 3, 3)] },
  },
  async (t) => {
    await t.step('The Recluse has shroud, so nothing can target it', () => t.my('Recluse').hover());
    await t.step('Search for an Aura', () => t.cast('Binder'));
    await t.until('chooseLibraryCards');
    await t.step('Pick the Rampart', () => t.choose(/Synthetic Rampart/));
    await t.step('It enters without a target: pick any creature', () => t.confirm());
    await t.step('Put it on the Recluse', () => t.my('Recluse').click());
    await expect(
      t.page.locator('.viewer-seat-area .bf-attach', { hasText: 'Synthetic Rampart' }),
    ).toBeVisible();
  },
);
