import { describe, expect, it } from 'vitest';
import { supportFlag } from './supportFlag';

describe('supportFlag', () => {
  it('shows no reason for an implemented card', () => {
    expect(supportFlag({ status: 'implemented' })).toEqual({
      short: 'Implemented',
      label: 'Implemented',
      tone: 'ok',
      reason: null,
    });
  });

  it('keeps the reason of a card that is not built yet', () => {
    const flag = supportFlag({ status: 'unimplemented', reason: 'A clause is not understood.' });
    expect(flag.short).toBe('Not impl.');
    expect(flag.tone).toBe('missing');
    expect(flag.reason).toBe('A clause is not understood.');
  });

  it('tells a card that stays out on purpose apart from one not built yet', () => {
    const flag = supportFlag({
      status: 'notPlanned',
      reason: 'Not legal in any supported format.',
    });
    expect(flag.short).toBe('Not planned');
    expect(flag.label).toBe('Not planned');
    expect(flag.tone).toBe('planned-out');
    expect(flag.reason).toBe('Not legal in any supported format.');
  });

  it('labels a partly supported card', () => {
    const flag = supportFlag({ status: 'partial', reason: 'Uses an override.' });
    expect(flag.short).toBe('Partial');
    expect(flag.label).toBe('Partially implemented');
    expect(flag.tone).toBe('warn');
  });
});
