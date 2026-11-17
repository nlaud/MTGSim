import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { CardStack } from './CardStack';
import {
  formatQty,
  getStackLayers,
  groupDigitsInText,
  isCountGreaterThan,
  sumQty,
} from './cardStackUtils';

describe('formatQty', () => {
  it('formats small numbers and single digits', () => {
    expect(formatQty(1)).toBe('1');
    expect(formatQty('4')).toBe('4');
  });

  it('formats thousands with commas', () => {
    expect(formatQty(1024)).toBe('1,024');
    expect(formatQty('1024')).toBe('1,024');
  });

  it('formats 10^12 without converting to number', () => {
    expect(formatQty('1000000000000')).toBe('1,000,000,000,000');
  });
});

describe('getStackLayers', () => {
  it('caps layers at 4 by default', () => {
    expect(getStackLayers(1)).toBe(1);
    expect(getStackLayers(2)).toBe(2);
    expect(getStackLayers(3)).toBe(3);
    expect(getStackLayers(4)).toBe(4);
    expect(getStackLayers(5)).toBe(4);
    expect(getStackLayers(100)).toBe(4);
    expect(getStackLayers('1000000000000')).toBe(4);
  });
});

describe('isCountGreaterThan', () => {
  it('correctly compares numbers and string quantities', () => {
    expect(isCountGreaterThan(4, 4)).toBe(false);
    expect(isCountGreaterThan(5, 4)).toBe(true);
    expect(isCountGreaterThan('4', 4)).toBe(false);
    expect(isCountGreaterThan('5', 4)).toBe(true);
    expect(isCountGreaterThan('1000000000000', 4)).toBe(true);
  });
});

describe('CardStack component', () => {
  it('renders front card and no back cards when count is 1', () => {
    const { container } = render(<CardStack count={1} front={<div>Front</div>} />);
    expect(screen.getByText('Front')).toBeInTheDocument();
    expect(container.querySelectorAll('.stack-back')).toHaveLength(0);
  });

  it('renders 3 back cards when count is 4 or more', () => {
    const { container } = render(
      <CardStack
        count={7}
        front={<div>Front</div>}
        renderBack={(i) => <div>Back {i}</div>}
        countBadge={<span className="stack-count">7</span>}
      />,
    );
    expect(screen.getByText('Front')).toBeInTheDocument();
    expect(container.querySelectorAll('.stack-back')).toHaveLength(3);
    expect(screen.getByText('7')).toBeInTheDocument();
  });
});

describe('sumQty', () => {
  it('adds quantities past 2^53 exactly', () => {
    expect(sumQty([{ qty: '9007199254740993' }, { qty: '2' }])).toBe('9007199254740995');
    expect(sumQty([])).toBe('0');
  });
});

describe('groupDigitsInText', () => {
  it('groups long numbers in a log line and leaves short ones', () => {
    expect(groupDigitsInText('Seat 1 creates 1000000000000 tokens')).toBe(
      'Seat 1 creates 1,000,000,000,000 tokens',
    );
    expect(groupDigitsInText('Seat 2 draws 7 cards')).toBe('Seat 2 draws 7 cards');
  });
});
