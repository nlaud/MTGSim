import { describe, expect, it } from 'vitest';
import {
  activatedAbilityLabel,
  formatCost,
  formatCosts,
  formatValue,
  summarizeEffect,
  summarizeEffects,
} from './abilitySummary';

describe('abilitySummary', () => {
  it('formats atomic values', () => {
    expect(formatValue({ fixed: '3' })).toBe('3');
    expect(formatValue('x')).toBe('X');
    expect(formatValue('eventAmount')).toBe('that much');
  });

  it('summarizes exiling from the top of a library', () => {
    expect(
      summarizeEffect({
        exileTopOfLibrary: { count: { fixed: '1' }, player: 'you', face_down: true, look: true },
      }),
    ).toBe('Exile the top card of your library face down and look at it');
    expect(
      summarizeEffect({
        exileTopOfLibrary: { count: { fixed: '2' }, player: 'you', face_down: false, look: false },
      }),
    ).toBe('Exile the top 2 cards of your library');
  });

  it('formats various costs', () => {
    expect(formatCost('tap')).toBe('{T}');
    expect(formatCost('sacrificeSelf')).toBe('Sacrifice this permanent');
    expect(formatCost({ loyalty: 1n })).toBe('[+1]');
    expect(formatCost({ loyalty: -2n })).toBe('[-2]');
    expect(formatCost({ loyalty: 0n })).toBe('[0]');
    expect(
      formatCost({
        mana: {
          generic: 1,
          white: 0,
          blue: 1,
          black: 0,
          red: 0,
          green: 0,
          colorless: 0,
          x: 0,
          hybrid: [],
          phyrexian: [],
          snow: 0,
        },
      }),
    ).toBe('{1}{U}');
    expect(formatCost({ payLife: { fixed: '2' } })).toBe('Pay 2 life');
    expect(formatCosts(['tap', { loyalty: 1n }])).toBe('{T}, [+1]');
  });

  it('summarizes effects cleanly', () => {
    expect(summarizeEffect({ draw: { count: { fixed: '1' }, player: 'you' } })).toBe('Draw 1 card');
    expect(summarizeEffect({ draw: { count: { fixed: '2' }, player: 'you' } })).toBe(
      'Draw 2 cards',
    );
    expect(
      summarizeEffect({
        dealDamage: {
          amount: { fixed: '3' },
          target: { target: { filter: 'anyTarget', count: 1, chooser: 'controller' } },
        },
      }),
    ).toBe('Deal 3 damage');
    expect(
      summarizeEffect({
        destroy: {
          target: { target: { filter: 'anyTarget', count: 1, chooser: 'controller' } },
          cant_be_regenerated: false,
        },
      }),
    ).toBe('Destroy target');
    expect(summarizeEffect('unattach')).toBe('Unattach');
    expect(
      summarizeEffect({
        attach: { target: { filter: 'anyTarget', count: 1, chooser: 'controller' } },
      }),
    ).toBe('Attach to target');
    expect(
      summarizeEffect({
        reflexiveTrigger: {
          ability: {
            trigger: { phase: { step: 'beginningOfEndStep', whose: 'you' } },
            effects: [],
            optional: false,
            interveningIf: null,
            limit: null,
          },
        },
      }),
    ).toBe('When you do, triggered ability');
    expect(summarizeEffects([])).toBe('No effect');
  });

  it('names counter kinds the way cards do', () => {
    const put = (counter: 'p1P1' | 'm1M1' | 'shield', count: string) =>
      summarizeEffect({
        putCounters: { target: { ref: 'source' }, counter, count: { fixed: count } },
      });
    expect(put('m1M1', '1')).toBe('Put 1 -1/-1 counter');
    expect(put('p1P1', '2')).toBe('Put 2 +1/+1 counters');
    expect(put('shield', '1')).toBe('Put 1 shield counter');
  });

  it('labels activated abilities by kind', () => {
    expect(
      activatedAbilityLabel({
        activated: {
          costs: [{ loyalty: 1n }],
          effects: [],
          is_mana_ability: false,
          restrictions: [],
          keyword: null,
        },
      }),
    ).toBe('Loyalty');
    expect(
      activatedAbilityLabel({
        activated: {
          costs: ['tap'],
          effects: [],
          is_mana_ability: true,
          restrictions: [],
          keyword: null,
        },
      }),
    ).toBe('Mana');
    expect(
      activatedAbilityLabel({
        activated: {
          costs: ['tap'],
          effects: [],
          is_mana_ability: false,
          restrictions: [],
          keyword: null,
        },
      }),
    ).toBe('Activated');
    expect(
      activatedAbilityLabel({
        activated: {
          costs: [{ crew: 2 }],
          effects: [],
          is_mana_ability: false,
          restrictions: [],
          keyword: null,
        },
      }),
    ).toBe('Crew');
    expect(
      activatedAbilityLabel({
        activated: {
          costs: [{ mana: { generic: 1 } as never }],
          effects: [{ attach: { target: {} as never } }],
          is_mana_ability: false,
          restrictions: [],
          keyword: null,
        },
      }),
    ).toBe('Equip');
  });
});
