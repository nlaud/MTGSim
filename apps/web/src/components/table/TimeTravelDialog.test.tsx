import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { TimeTravelDialog } from './TimeTravelDialog';

const options = [
  { id: 10, name: 'Test Relic', copies: 1, counters: 1 },
  { id: 11, name: 'Test Echo', copies: 2, counters: 3 },
];

describe('TimeTravelDialog', () => {
  it('changes nothing until a card is clicked', () => {
    const onConfirm = vi.fn();
    render(<TimeTravelDialog sourceName="Test Clock" options={options} onConfirm={onConfirm} />);
    expect(screen.getByRole('status').textContent).toBe('No changes.');
    fireEvent.click(screen.getByRole('button', { name: /Confirm/ }));
    expect(onConfirm).toHaveBeenCalledWith([]);
  });

  it('cycles each copy of a card through add, remove and no change', () => {
    const onConfirm = vi.fn();
    render(<TimeTravelDialog sourceName="Test Clock" options={options} onConfirm={onConfirm} />);
    const relic = screen.getByRole('button', { name: /Test Relic/ });
    const [first, second] = screen.getAllByRole('button', { name: /Test Echo/ });
    if (!first || !second) throw new Error('two copies expected');
    fireEvent.click(first);
    fireEvent.click(second);
    fireEvent.click(second);
    fireEvent.click(relic);
    fireEvent.click(relic);
    fireEvent.click(relic);
    fireEvent.click(screen.getByRole('button', { name: /Confirm/ }));
    expect(onConfirm).toHaveBeenCalledWith([
      [11, true],
      [11, false],
    ]);
  });
});
