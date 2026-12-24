import { describe, expect, it } from 'vitest';
import type { Filter } from '../../generated/Filter';
import { costAction } from './describeCost';

describe('costAction', () => {
  it('names a keyword cost by its action', () => {
    expect(costAction([{ collectEvidence: 4 }])).toBe('Collect evidence 4');
    expect(costAction(['forage'])).toBe('Forage');
    expect(costAction([{ exileOthersFromGraveyard: 2 }])).toBe(
      'Exile 2 other cards from your graveyard',
    );
    expect(costAction([{ blight: 1 }])).toBe('Blight 1');
    expect(costAction([{ teamwork: 3 }])).toBe(
      'Tap creatures you control with total power 3 or more',
    );
    expect(costAction([{ promiseGift: 'extraTurn' }])).toBe('Promise an opponent an extra turn');
  });

  it('names other costs by what is paid', () => {
    expect(costAction([{ payLife: { fixed: '2' } }])).toBe('Pay 2 life');
    expect(costAction(['sacrificeGranter'])).toBe('Pay the cost');
    expect(costAction([{ discardCard: { fixed: '2' } }])).toBe('Discard 2 cards');
    expect(
      costAction([{ sacrifice: { filter: { hasType: 'creature' }, count: { fixed: '1' } } }]),
    ).toBe('Sacrifice a creature');
    expect(costAction([{ genericMana: { fixed: '2' } }, { payLife: { fixed: '2' } }])).toBe(
      'Pay {2} and 2 life',
    );
  });

  it('names a color that the tapped creatures share as an adjective', () => {
    const colors: Filter = { or: [{ color: 'green' }, { color: 'red' }] };
    expect(
      costAction([
        {
          tapUntapped: {
            filter: { and: [{ hasType: 'creature' }, colors] },
            count: { fixed: '2' },
          },
        },
      ]),
    ).toBe('Tap 2 untapped green or red creatures you control');
  });
});
