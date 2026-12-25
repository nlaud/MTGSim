import type { Page } from '@playwright/test';
import { test } from '../../e2e/fixtures';
import type { Color } from '../../src/generated/Color';
import type { TokenDef } from '../../src/generated/TokenDef';
import { counted, mechanic, token } from './play';

test.describe.configure({ timeout: 150_000 });

interface Fight {
  rule: string;
  title: string;
  caption: string;
  attackers: TokenDef[];
  blockers?: TokenDef[];
  attack: string;
  attacking?: string[];
  onAttack?: string;
  block?: string;
  blocks?: [blocker: string, attacker: string][];
  onBlock?: string;
  result: string;
  /** How often to pass priority to see the result. */
  passes?: number;
  assign?: string;
  life: [me: number, opp: number];
  /** What the table shows at the end: a part of a tile, or null when the creature is gone. */
  mine?: Record<string, string | null>;
  theirs?: Record<string, string | null>;
}

const ogre = token('Plain Ogre', 3, 3);
const raider = token('Plain Raider', 2, 2);
const colored = (color: Color) => ({ colors: [color] });

const FIGHTS: Fight[] = [
  {
    rule: '702.2',
    title: 'Deathtouch',
    caption: 'A 1/1 with deathtouch destroys the 5/5 that blocks it.',
    attackers: [token('Venom Imp', 1, 1, ['deathtouch'])],
    blockers: [token('Big Ogre', 5, 5)],
    attack: 'The 1/1 with deathtouch attacks',
    block: 'Seat 2 blocks with a 5/5',
    blocks: [['Big Ogre', 'Venom Imp']],
    result: 'One damage is enough: both creatures die',
    life: [20, 20],
    mine: { 'Venom Imp': null },
    theirs: { 'Big Ogre': null },
  },
  {
    rule: '702.3',
    title: 'Defender',
    caption: 'A creature with defender cannot be declared as an attacker.',
    attackers: [token('Stone Wall', 0, 5, ['defender']), raider],
    attack: 'Only the Raider is outlined: the wall with defender cannot attack',
    attacking: ['Plain Raider'],
    result: 'The Raider deals its damage alone',
    life: [20, 18],
  },
  {
    rule: '702.4',
    title: 'Double strike',
    caption: 'A 2/2 with double strike deals its damage two times.',
    attackers: [token('Twin Blade', 2, 2, ['doubleStrike'])],
    attack: 'The 2/2 with double strike attacks',
    result: 'It deals 2 damage in each of the two damage steps',
    life: [20, 16],
    passes: 2,
  },
  {
    rule: '702.7',
    title: 'First strike',
    caption: 'First strike damage comes first, so the blocker dies and deals none.',
    attackers: [token('Quick Lancer', 3, 1, ['firstStrike'])],
    blockers: [ogre],
    attack: 'The 3/1 with first strike attacks',
    block: 'Seat 2 blocks with a 3/3',
    blocks: [['Plain Ogre', 'Quick Lancer']],
    result: 'The blocker dies first and deals no damage',
    life: [20, 20],
    mine: { 'Quick Lancer': '3/1' },
    theirs: { 'Plain Ogre': null },
    passes: 2,
  },
  {
    rule: '702.9',
    title: 'Flying',
    caption: 'A creature with flying is blocked only by creatures with flying or reach.',
    attackers: [token('Sky Drake', 3, 3, ['flying'])],
    blockers: [ogre, token('Web Spider', 1, 4, ['reach'])],
    attack: 'The creature with flying attacks',
    block: 'The Ogre cannot block it. The Spider with reach can, but stays back',
    result: 'The Drake deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.12',
    title: 'Indestructible',
    caption: 'Lethal damage does not destroy a creature with indestructible.',
    attackers: [token('Iron Idol', 2, 2, ['indestructible'])],
    blockers: [token('Big Ogre', 5, 5)],
    attack: 'The 2/2 with indestructible attacks',
    block: 'Seat 2 blocks with a 5/5',
    blocks: [['Big Ogre', 'Iron Idol']],
    result: 'It takes 5 damage and stays on the battlefield',
    life: [20, 20],
    mine: { 'Iron Idol': '' },
  },
  {
    rule: '702.13',
    title: 'Intimidate',
    caption: 'Only artifact creatures and creatures that share a color can block.',
    attackers: [token('Dread Knight', 3, 3, ['intimidate'], colored('black'))],
    blockers: [
      token('Red Ogre', 3, 3, [], colored('red')),
      token('Black Ghoul', 1, 1, [], colored('black')),
    ],
    attack: 'The black creature with intimidate attacks',
    block: 'The red Ogre cannot block it. The black Ghoul can, but stays back',
    result: 'The Knight deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.15',
    title: 'Lifelink',
    caption: 'Damage of a creature with lifelink also gives that much life.',
    attackers: [token('Kind Angel', 4, 4, ['lifelink'])],
    attack: 'The 4/4 with lifelink attacks',
    result: 'Seat 2 loses 4 life, and Seat 1 gains 4',
    life: [24, 16],
  },
  {
    rule: '702.17',
    title: 'Reach',
    caption: 'A creature with reach can block a creature with flying.',
    attackers: [token('Sky Drake', 2, 2, ['flying'])],
    blockers: [ogre, token('Web Spider', 2, 4, ['reach'])],
    attack: 'The creature with flying attacks',
    block: 'The Spider with reach blocks it',
    blocks: [['Web Spider', 'Sky Drake']],
    result: 'The Drake dies, and Seat 2 loses no life',
    life: [20, 20],
    mine: { 'Sky Drake': null },
  },
  {
    rule: '702.20',
    title: 'Vigilance',
    caption: 'Attacking does not tap a creature with vigilance.',
    attackers: [token('Alert Guard', 3, 3, ['vigilance']), raider],
    attack: 'The Guard with vigilance attacks with the Raider',
    result: 'The Raider is tapped, and the Guard is still untapped',
    life: [20, 15],
  },
  {
    rule: '702.23',
    title: 'Rampage',
    caption: 'Rampage 2 gives +2/+2 for each blocker beyond the first.',
    attackers: [token('Wild Boar', 3, 3, [counted('rampage', 2)])],
    blockers: [token('First Guard', 1, 3), token('Second Guard', 1, 3)],
    attack: 'The 3/3 with rampage 2 attacks',
    block: 'Seat 2 blocks with two creatures',
    blocks: [
      ['First Guard', 'Wild Boar'],
      ['Second Guard', 'Wild Boar'],
    ],
    onBlock: 'Rampage triggers for the second blocker: the Boar is a 5/5',
    result: 'Go to combat damage',
    life: [20, 20],
    theirs: { 'First Guard': null },
    assign: 'The Boar divides its 5 damage',
  },
  {
    rule: '702.25',
    title: 'Flanking',
    caption: 'A blocker without flanking gets -1/-1.',
    attackers: [token('Swift Rider', 2, 2, [{ kind: 'flanking' }])],
    blockers: [ogre],
    attack: 'The 2/2 with flanking attacks',
    block: 'The Ogre, a 3/3 without flanking, blocks it',
    blocks: [['Plain Ogre', 'Swift Rider']],
    onBlock: 'Flanking triggers: the Ogre is a 2/2 this turn',
    result: '2 damage now destroys the Ogre',
    life: [20, 20],
    theirs: { 'Plain Ogre': null },
  },
  {
    rule: '702.28',
    title: 'Shadow',
    caption: 'Only a creature with shadow can block a creature with shadow.',
    attackers: [token('Dusk Shade', 3, 1, ['shadow'])],
    blockers: [ogre, token('Pale Shade', 1, 1, ['shadow'])],
    attack: 'The creature with shadow attacks',
    block: 'The Ogre cannot block it. The other Shade can, but stays back',
    result: 'The Shade deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.31',
    title: 'Horsemanship',
    caption: 'Only a creature with horsemanship can block it.',
    attackers: [token('Steppe Rider', 3, 2, ['horsemanship'])],
    blockers: [ogre, token('Border Rider', 1, 1, ['horsemanship'])],
    attack: 'The creature with horsemanship attacks',
    block: 'The Ogre cannot block it. The other Rider can, but stays back',
    result: 'The Rider deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.36',
    title: 'Fear',
    caption: 'Only artifact creatures and black creatures can block it.',
    attackers: [token('Night Terror', 3, 3, ['fear'], colored('black'))],
    blockers: [
      token('Green Ogre', 3, 3, [], colored('green')),
      token('Black Ghoul', 1, 1, [], colored('black')),
    ],
    attack: 'The creature with fear attacks',
    block: 'The green Ogre cannot block it. The black Ghoul can, but stays back',
    result: 'The Terror deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.45',
    title: 'Bushido',
    caption: 'Bushido 2 gives +2/+2 when the creature blocks or is blocked.',
    attackers: [token('Calm Duelist', 2, 2, [counted('bushido', 2)])],
    blockers: [ogre],
    attack: 'The 2/2 with bushido 2 attacks',
    block: 'Seat 2 blocks with a 3/3',
    blocks: [['Plain Ogre', 'Calm Duelist']],
    onBlock: 'Bushido triggers: the Duelist is a 4/4 this turn',
    result: 'The Duelist wins the fight and stays',
    life: [20, 20],
    mine: { 'Calm Duelist': '4/' },
    theirs: { 'Plain Ogre': null },
  },
  {
    rule: '702.64',
    title: 'Absorb',
    caption: 'Absorb 2 prevents 2 of the damage from each source.',
    attackers: [token('Shell Beast', 3, 2, [counted('absorb', 2)])],
    blockers: [ogre],
    attack: 'The 3/2 with absorb 2 attacks',
    block: 'Seat 2 blocks with a 3/3',
    blocks: [['Plain Ogre', 'Shell Beast']],
    result: '2 of the 3 damage is prevented, so the Beast stays',
    life: [20, 20],
    mine: { 'Shell Beast': '' },
    theirs: { 'Plain Ogre': null },
  },
  {
    rule: '702.68',
    title: 'Frenzy',
    caption: 'Frenzy 2 gives +2/+0 when the creature is not blocked.',
    attackers: [token('Mad Gnasher', 1, 3, [counted('frenzy', 2)])],
    blockers: [ogre],
    attack: 'The 1/3 with frenzy 2 attacks',
    block: 'Seat 2 does not block',
    onBlock: 'Frenzy triggers: the Gnasher gets +2/+0',
    result: 'It deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.70',
    title: 'Poisonous',
    caption: 'Combat damage to a player also gives poison counters.',
    attackers: [token('Green Viper', 2, 2, [counted('poisonous', 1)])],
    attack: 'The 2/2 with poisonous 1 attacks',
    result: 'It deals 2 damage, then its trigger gives a poison counter',
    life: [20, 18],
    passes: 2,
  },
  {
    rule: '702.80',
    title: 'Wither',
    caption: 'Damage to a creature is dealt as -1/-1 counters.',
    attackers: [token('Rot Imp', 2, 4, ['wither'])],
    blockers: [token('Big Ogre', 3, 5)],
    attack: 'The 2/4 with wither attacks',
    block: 'Seat 2 blocks with a 3/5',
    blocks: [['Big Ogre', 'Rot Imp']],
    result: 'The Ogre gets two -1/-1 counters: it is a 1/3',
    life: [20, 20],
    theirs: { 'Big Ogre': '1/3' },
  },
  {
    rule: '702.83',
    title: 'Exalted',
    caption: 'A creature that attacks alone gets +1/+1 for each exalted.',
    attackers: [
      token('Lone Knight', 2, 2, [{ kind: 'exalted' }]),
      token('Quiet Squire', 1, 1, [{ kind: 'exalted' }]),
    ],
    attack: 'The Knight attacks alone, with two exalted creatures in play',
    attacking: ['Lone Knight'],
    onAttack: 'Exalted triggers two times: the Knight is a 4/4',
    result: 'It deals 4 damage to Seat 2',
    life: [20, 16],
  },
  {
    rule: '702.90',
    title: 'Infect',
    caption: 'Damage to a player is dealt as poison counters.',
    attackers: [token('Plague Rat', 3, 3, ['infect'])],
    attack: 'The 3/3 with infect attacks',
    result: 'Seat 2 loses no life and gets 3 poison counters',
    life: [20, 20],
  },
  {
    rule: '702.91',
    title: 'Battle cry',
    caption: 'Each other attacking creature gets +1/+0.',
    attackers: [
      token('War Drummer', 2, 2, [{ kind: 'battleCry' }]),
      raider,
      token('Plain Elf', 1, 1),
    ],
    attack: 'The Drummer with battle cry attacks with two others',
    onAttack: 'Battle cry triggers: the two others get +1/+0',
    result: 'They deal 2, 3 and 2 damage to Seat 2',
    life: [20, 13],
  },
  {
    rule: '702.105',
    title: 'Dethrone',
    caption: 'It gets a +1/+1 counter when it attacks the player with the most life.',
    attackers: [token('Bold Rebel', 2, 2, [{ kind: 'dethrone' }])],
    attack: 'Seat 2 has the most life, tied. The 2/2 with dethrone attacks',
    onAttack: 'Dethrone triggers: a +1/+1 counter',
    result: 'It deals 3 damage to Seat 2',
    life: [20, 17],
    mine: { 'Bold Rebel': '3/3' },
  },
  {
    rule: '702.111',
    title: 'Menace',
    caption: 'Only two or more creatures together can block it.',
    attackers: [token('Grim Brute', 4, 4, ['menace'])],
    blockers: [ogre, token('Small Goat', 1, 1)],
    attack: 'The 4/4 with menace attacks',
    block: 'Seat 2 needs two blockers: the Ogre and the Goat block together',
    blocks: [
      ['Plain Ogre', 'Grim Brute'],
      ['Small Goat', 'Grim Brute'],
    ],
    result: 'Go to combat damage',
    assign: 'Assign 3 to the Ogre and 1 to the Goat',
    life: [20, 20],
    theirs: { 'Plain Ogre': null, 'Small Goat': null },
  },
  {
    rule: '702.118',
    title: 'Skulk',
    caption: 'Creatures with greater power cannot block it.',
    attackers: [token('Sly Rat', 1, 1, ['skulk'])],
    blockers: [ogre, token('Small Goat', 1, 1)],
    attack: 'The 1/1 with skulk attacks',
    block: 'The 3/3 cannot block it. The 1/1 can, but stays back',
    result: 'The Rat deals 1 damage to Seat 2',
    life: [20, 19],
  },
  {
    rule: '702.121',
    title: 'Melee',
    caption: 'It gets +1/+1 for each opponent it and the others attack.',
    attackers: [token('Proud Knight', 2, 2, [{ kind: 'melee' }])],
    attack: 'The 2/2 with melee attacks',
    onAttack: 'Melee triggers: +1/+1 for the one opponent',
    result: 'It deals 3 damage to Seat 2',
    life: [20, 17],
  },
  {
    rule: '702.130',
    title: 'Afflict',
    caption: 'When it becomes blocked, the defending player loses life.',
    attackers: [token('Cruel Jackal', 3, 3, [counted('afflict', 2)])],
    blockers: [token('Big Ogre', 5, 5)],
    attack: 'The 3/3 with afflict 2 attacks',
    block: 'Seat 2 blocks with a 5/5',
    blocks: [['Big Ogre', 'Cruel Jackal']],
    onBlock: 'Afflict triggers: Seat 2 loses 2 life',
    result: 'The Jackal dies, but the 2 life stay lost',
    life: [20, 18],
    mine: { 'Cruel Jackal': null },
  },
  {
    rule: '702.149',
    title: 'Training',
    caption: 'It gets a +1/+1 counter when it attacks with a stronger creature.',
    attackers: [token('Young Trainee', 1, 1, [{ kind: 'training' }]), ogre],
    attack: 'The 1/1 with training attacks with a 3/3',
    onAttack: 'Training triggers: a +1/+1 counter',
    result: 'They deal 2 and 3 damage to Seat 2',
    life: [20, 15],
    mine: { 'Young Trainee': '2/2' },
  },
  {
    rule: '702.164',
    title: 'Toxic',
    caption: 'Its combat damage to a player also gives poison counters.',
    attackers: [token('Venom Adder', 1, 1, [counted('toxic', 2)])],
    attack: 'The 1/1 with toxic 2 attacks',
    result: 'Seat 2 loses 1 life and gets 2 poison counters',
    life: [20, 19],
  },
];

async function record(page: Page, fight: Fight) {
  const { rule, title, caption, attackers, blockers = [] } = fight;
  await mechanic(
    page,
    {
      rule,
      title,
      caption,
      me: { tokens: attackers },
      opp: { tokens: blockers },
      before: (t) => t.untilStep('declareAttackers'),
    },
    async (t) => {
      await t.step(fight.attack, () =>
        t.attack(...(fight.attacking ?? attackers.map(({ name }) => name))),
      );
      if (fight.onAttack) await t.step(fight.onAttack, () => t.settleTriggers());
      if (fight.block) await t.block(fight.block, ...(fight.blocks ?? []));
      else await t.untilStep('declareBlockers');
      if (fight.onBlock) await t.step(fight.onBlock, () => t.resolve());
      await t.step(fight.result, async () => {
        for (let i = 0; i < (fight.passes ?? 1); i++) await t.pass();
        if (fight.assign) await t.asked('assignCombatDamage');
      });
      if (fight.assign) await t.step(fight.assign, () => t.confirm());
      await t.lives(...fight.life);
      for (const [name, text] of Object.entries(fight.mine ?? {})) await t.shows(t.my(name), text);
      for (const [name, text] of Object.entries(fight.theirs ?? {})) {
        await t.shows(t.their(name), text);
      }
    },
  );
}

for (const fight of FIGHTS) {
  test(`${fight.rule} ${fight.title}`, ({ page }) => record(page, fight));
}
