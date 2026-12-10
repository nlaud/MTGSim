import { act, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { RandomResult } from '../../generated/RandomResult';
import { RandomResultsOverlay } from './RandomResultsOverlay';
import { describeRandomResult } from './randomResults';

const coin: RandomResult = {
  seq: 0,
  seat: 0,
  kind: 'coin',
  coin: 'tails',
  won: true,
  sides: 0,
  natural: 0,
  result: 0,
};
const die: RandomResult = {
  seq: 1,
  seat: 1,
  kind: 'die',
  coin: null,
  won: null,
  sides: 20,
  natural: 7,
  result: 9,
};

describe('describeRandomResult', () => {
  it('says the side and the outcome of a flip', () => {
    expect(describeRandomResult(coin, 'Ann')).toBe('Ann flips tails, wins the flip');
  });
  it('says the natural number when a die roll was modified', () => {
    expect(describeRandomResult(die, 'Bo')).toBe('Bo rolls a d20: 9 (natural 7)');
  });
});

describe('RandomResultsOverlay', () => {
  it('shows only results that arrive after it opened', () => {
    const { rerender } = render(
      <RandomResultsOverlay results={[coin]} playerNames={['Ann', 'Bo']} />,
    );
    expect(screen.queryByRole('status')).toBeNull();
    act(() => {
      rerender(<RandomResultsOverlay results={[coin, die]} playerNames={['Ann', 'Bo']} />);
    });
    expect(screen.getByRole('status')).toHaveTextContent('Bo rolls a d20: 9 (natural 7)');
    expect(screen.getByRole('status')).not.toHaveTextContent('Ann flips');
  });
});
