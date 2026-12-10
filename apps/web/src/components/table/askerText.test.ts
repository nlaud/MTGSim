import { describe, expect, it } from 'vitest';
import { askerText } from './askerText';

describe('askerText', () => {
  it('gives the name and the text of the ability that asks, with ~ as the name', () => {
    expect(
      askerText({
        kind: 'chooseOptional',
        skipsStep: false,
        seat: 0,
        ability: 1,
        sourceName: 'Synthetic Spiritcaller',
        text: 'When ~ enters, you may draw a card.',
      }),
    ).toEqual({
      name: 'Synthetic Spiritcaller',
      text: 'When Synthetic Spiritcaller enters, you may draw a card.',
    });
  });

  it('gives nothing when the text is unknown or the question shows none', () => {
    expect(
      askerText({
        kind: 'chooseOptional',
        skipsStep: false,
        seat: 0,
        ability: 1,
        sourceName: 'X',
        text: '',
      }),
    ).toBeUndefined();
    expect(askerText({ kind: 'mulligan', seat: 0, mulliganCount: 0 })).toBeUndefined();
    expect(askerText(null)).toBeUndefined();
  });
});
