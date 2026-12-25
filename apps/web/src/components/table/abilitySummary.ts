import type { Cost } from '../../generated/Cost';
import type { CounterKind } from '../../generated/CounterKind';
import type { Effect } from '../../generated/Effect';
import type { Value } from '../../generated/Value';
import type { Ability } from '../../generated/Ability';
import { KEYWORD_NAMES } from './keywordNames';
import { formatManaCost } from './manaCost';

const COUNTER_NAMES: Record<Exclude<CounterKind, `keyword:${string}`>, string> = {
  p1P1: '+1/+1',
  m1M1: '-1/-1',
  loyalty: 'loyalty',
  defense: 'defense',
  lore: 'lore',
  shield: 'shield',
  stun: 'stun',
  level: 'level',
  charge: 'charge',
  poison: 'poison',
  energy: 'energy',
  experience: 'experience',
  ticket: 'ticket',
  finality: 'finality',
  hone: 'hone',
  rad: 'rad',
  time: 'time',
  age: 'age',
  fade: 'fade',
};

export function counterName(kind: CounterKind): string {
  return kind.startsWith('keyword:')
    ? kind.slice('keyword:'.length)
    : COUNTER_NAMES[kind as keyof typeof COUNTER_NAMES];
}

export function formatValue(val: Value): string {
  if (typeof val === 'object' && 'fixed' in val) {
    return val.fixed;
  }
  if (val === 'x') {
    return 'X';
  }
  if (val === 'eventAmount') {
    return 'that much';
  }
  return 'X';
}

export function formatCost(cost: Cost): string {
  if (cost === 'tap') {
    return '{T}';
  }
  if (cost === 'sacrificeSelf') {
    return 'Sacrifice this permanent';
  }
  if (typeof cost === 'object') {
    if ('mana' in cost) {
      return formatManaCost(cost.mana);
    }
    if ('loyalty' in cost) {
      const delta = cost.loyalty;
      if (delta > 0n) return `[+${delta.toString()}]`;
      if (delta < 0n) return `[${delta.toString()}]`;
      return '[0]';
    }
    if ('payLife' in cost) {
      return `Pay ${formatValue(cost.payLife)} life`;
    }
    if ('sacrifice' in cost) {
      return 'Sacrifice';
    }
    if ('crew' in cost) {
      return `Crew ${cost.crew.toString()}`;
    }
    if ('saddle' in cost) {
      return `Saddle ${cost.saddle.toString()}`;
    }
    if ('discardCard' in cost) {
      const c = formatValue(cost.discardCard);
      return `Discard ${c} card${c === '1' ? '' : 's'}`;
    }
  }
  return 'Cost';
}

export function formatCosts(costs: Cost[]): string {
  if (costs.length === 0) return 'Free';
  return costs.map(formatCost).join(', ');
}

const WORD_EFFECTS: Record<Extract<Effect, string>, string> = {
  unattach: 'Unattach',
  swapWithAuraInHand: 'Exchange this with an Aura card in your hand',
  nextCardText: '',
  venture: 'Venture into the dungeon',
  chooseColor: 'Choose a color',
  chooseSector: 'Choose a sector',
  limitBlocksToSectors: 'Creatures can be blocked only in their own sector',
  eachPlayerChoosesParty: 'Each player chooses a party',
  becomeSolved: 'Solve the Case',
  stationCounters: 'Put charge counters on this',
  openAttraction: 'Open an Attraction',
  proliferate: 'Proliferate',
  cascade: 'Cascade',
  populate: 'Populate',
  exploit: 'Sacrifice a creature',
  encode: 'encode this card on a creature you control',
  myriad: 'Make a token for each other opponent',
  demonstrate: 'An opponent of your choice copies this spell too',
  learn: 'Learn',
  attachToCreatedToken: 'Attach this to the token',
  unearthSource: 'Return this card from your graveyard until the next end step',
  returnEarthbent: 'Return that land tapped',
  returnCrafted: 'Return this card transformed',
};

export function summarizeEffect(eff: Effect): string {
  if (typeof eff === 'string') {
    return WORD_EFFECTS[eff];
  }
  if ('dealDamage' in eff) {
    return `Deal ${formatValue(eff.dealDamage.amount)} damage`;
  }
  if ('draw' in eff) {
    const c = formatValue(eff.draw.count);
    return `Draw ${c} card${c === '1' ? '' : 's'}`;
  }
  if ('gainLife' in eff) {
    return `Gain ${formatValue(eff.gainLife.amount)} life`;
  }
  if ('loseLife' in eff) {
    return `Lose ${formatValue(eff.loseLife.amount)} life`;
  }
  if ('destroy' in eff) {
    return 'Destroy target';
  }
  if ('tokenOfSource' in eff) {
    return 'Create a token copy of this card';
  }
  if ('exile' in eff) {
    return 'Exile target';
  }
  if ('exileFaceDown' in eff) {
    return 'Exile target face down';
  }
  if ('exileTopOfLibrary' in eff) {
    const { count, player, face_down, look } = eff.exileTopOfLibrary;
    const c = formatValue(count);
    const cards = c === '1' ? 'card' : `${c} cards`;
    const library = player === 'you' ? 'your library' : 'a library';
    const hidden = face_down ? ' face down' : '';
    const peek = look ? ` and look at ${c === '1' ? 'it' : 'them'}` : '';
    return `Exile the top ${cards} of ${library}${hidden}${peek}`;
  }
  if ('returnExiledWith' in eff) {
    return 'Return the cards exiled with this';
  }
  if ('createToken' in eff) {
    const t = eff.createToken;
    const c = formatValue(t.count);
    return `Create ${c} ${t.power.toString()}/${t.toughness.toString()} token${c === '1' ? '' : 's'}`;
  }
  if ('createTokenCopy' in eff) {
    return 'Create a token copy of target';
  }
  if ('putCounters' in eff) {
    const c = formatValue(eff.putCounters.count);
    return `Put ${c} ${counterName(eff.putCounters.counter)} counter${c === '1' ? '' : 's'}`;
  }
  if ('counterSpell' in eff) {
    return 'Counter target spell';
  }
  if ('tap' in eff) {
    return 'Tap target';
  }
  if ('untap' in eff) {
    return 'Untap target';
  }
  if ('addMana' in eff) {
    return 'Add mana';
  }
  if ('continuousMod' in eff) {
    const p = eff.continuousMod.power_mod;
    const t = eff.continuousMod.toughness_mod;
    const signP = p >= 0 ? `+${p.toString()}` : p.toString();
    const signT = t >= 0 ? `+${t.toString()}` : t.toString();
    return `${signP}/${signT} until end of turn`;
  }
  if ('continuous' in eff) {
    const mods = eff.continuous.modifications;
    if (mods.some((m) => typeof m === 'object' && 'changeController' in m)) {
      return 'Gain control of target';
    }
    const ptMod = mods.find((m) => typeof m === 'object' && 'modifyPt' in m);
    if (ptMod && typeof ptMod === 'object' && 'modifyPt' in ptMod) {
      const p = ptMod.modifyPt.power;
      const t = ptMod.modifyPt.toughness;
      const signP = p >= 0 ? `+${p.toString()}` : p.toString();
      const signT = t >= 0 ? `+${t.toString()}` : t.toString();
      return `${signP}/${signT} until end of turn`;
    }
    return 'Continuous effect';
  }
  if ('copySpell' in eff) {
    return 'Copy target spell';
  }
  if ('copyAbility' in eff) {
    return 'Copy target ability';
  }
  if ('attach' in eff) {
    return 'Attach to target';
  }
  if ('createReplacement' in eff) {
    return 'Replacement effect';
  }
  if ('createDelayedTrigger' in eff) {
    return `Delayed trigger${eff.createDelayedTrigger.until_end_of_turn ? ' until end of turn' : ''}`;
  }
  if ('grantTrigger' in eff) {
    return `Grant triggered ability${eff.grantTrigger.until_end_of_turn ? ' until end of turn' : ''}`;
  }
  if ('reflexiveTrigger' in eff) {
    return 'When you do, triggered ability';
  }
  if ('noteAmount' in eff) {
    return 'Note an amount';
  }
  if ('preventDamageFromChosenSource' in eff) {
    return 'Prevent damage from a source of your choice';
  }
  if ('modal' in eff) {
    return `Choose modes (${eff.modal.modes.length.toString()} options)`;
  }
  return effectKindInWords(eff);
}

function effectKindInWords(eff: Exclude<Effect, string>): string {
  const kind = Object.keys(eff)[0] ?? '';
  const words = kind.replace(/([a-z0-9])([A-Z])/g, '$1 $2').toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function summarizeEffects(effects: Effect[]): string {
  if (effects.length === 0) return 'No effect';
  return effects.map(summarizeEffect).join('; ');
}

export type ActivatedAbility = Extract<Ability, { activated: unknown }>;

export function activatedAbilityLabel({ activated }: ActivatedAbility): string {
  if (activated.costs.some((c) => typeof c === 'object' && 'loyalty' in c)) return 'Loyalty';
  if (activated.is_mana_ability) return 'Mana';
  if (activated.keyword) return KEYWORD_NAMES[activated.keyword];
  if (activated.costs.some((c) => typeof c === 'object' && 'crew' in c)) return 'Crew';
  if (activated.effects.some((e) => typeof e === 'object' && 'attach' in e)) return 'Equip';
  return 'Activated';
}

export function formatCardText(text: string, cardName?: string | null): string {
  if (!text) return '';
  const name = cardName && cardName.trim() !== '' ? cardName.trim() : 'this card';
  return text.replaceAll('~', name);
}
