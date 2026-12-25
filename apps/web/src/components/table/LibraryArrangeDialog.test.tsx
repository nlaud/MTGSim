import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { LibraryArrangeDialog } from './LibraryArrangeDialog';

const cards = [
  { groupId: 10, cardId: 'a', name: 'Test Alpha' },
  { groupId: 11, cardId: 'b', name: 'Test Beta' },
];

describe('LibraryArrangeDialog', () => {
  it('lets a player split cards between top and bottom when scrying', () => {
    const onAnswer = vi.fn();
    render(<LibraryArrangeDialog kind="scry" cards={cards} onAnswer={onAnswer} />);
    expect(screen.getByRole('dialog', { name: 'Scry 2' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Put Test Alpha on bottom' }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onAnswer).toHaveBeenCalledWith([11], [10]);
  });

  it('uses graveyard wording when surveiling', () => {
    const onAnswer = vi.fn();
    render(<LibraryArrangeDialog kind="surveil" cards={cards} onAnswer={onAnswer} />);
    expect(screen.getByRole('dialog', { name: 'Surveil 2' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'All graveyard' }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onAnswer).toHaveBeenCalledWith([], [10, 11]);
  });

  it('names the opponent when fatesealing', () => {
    render(
      <LibraryArrangeDialog kind="fateseal" cards={cards} ownerName="Seat 2" onAnswer={vi.fn()} />,
    );
    expect(screen.getByRole('dialog', { name: 'Fateseal 2' })).toBeInTheDocument();
    expect(screen.getByText(/Seat 2's library/)).toBeInTheDocument();
  });

  it('offers the graveyard for explore and the bottom of the library for clash', () => {
    const one = cards.slice(0, 1);
    const { unmount } = render(
      <LibraryArrangeDialog kind="explore" cards={one} onAnswer={vi.fn()} />,
    );
    expect(screen.getByRole('button', { name: /on graveyard/ })).toBeInTheDocument();
    unmount();
    render(<LibraryArrangeDialog kind="clash" cards={one} onAnswer={vi.fn()} />);
    expect(screen.getByRole('button', { name: /on bottom/ })).toBeInTheDocument();
  });

  it('moves the selected card with the keyboard, also past the end of the top', () => {
    const onAnswer = vi.fn();
    render(<LibraryArrangeDialog kind="surveil" cards={cards} onAnswer={onAnswer} />);
    fireEvent.keyDown(screen.getByRole('group', { name: 'Test Beta, Top 2' }), {
      key: 'ArrowLeft',
      altKey: true,
    });
    const alpha = screen.getByRole('group', { name: 'Test Alpha, Top 2' });
    fireEvent.keyDown(alpha, { key: 'ArrowRight', altKey: true });
    expect(screen.getByRole('group', { name: 'Test Alpha, Graveyard' })).toHaveFocus();
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onAnswer).toHaveBeenCalledWith([11], [10]);
  });

  it.each([
    ['reorder', 'Top'],
    ['reorderBottom', 'Bottom'],
    ['place', 'Top'],
  ] as const)('changes the order of the cards for %s', (kind, place) => {
    const onAnswer = vi.fn();
    render(<LibraryArrangeDialog kind={kind} cards={cards} onAnswer={onAnswer} />);
    expect(screen.queryByRole('button', { name: /^Put / })).not.toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole('group', { name: `Test Alpha, ${place} 1` }), {
      key: 'ArrowRight',
      altKey: true,
    });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onAnswer).toHaveBeenCalledWith([11, 10], []);
  });
});
