import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { LibraryOrderDialog } from './LibraryOrderDialog';

const cards = [
  { id: 4, name: 'Bear' },
  { id: 5, name: 'Wolf' },
  { id: 6, name: 'Hawk' },
];

describe('LibraryOrderDialog', () => {
  it('sends the cards in the order they were clicked', () => {
    const onAnswer = vi.fn();
    render(<LibraryOrderDialog cards={cards} onAnswer={onAnswer} />);
    fireEvent.click(screen.getByRole('button', { name: /Hawk/ }));
    fireEvent.click(screen.getByRole('button', { name: /Bear/ }));
    fireEvent.click(screen.getByRole('button', { name: /Wolf/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm order' }));
    expect(onAnswer).toHaveBeenCalledWith([6, 4, 5]);
  });

  it('numbers the picked cards and waits until every card has a place', () => {
    render(<LibraryOrderDialog cards={cards} onAnswer={vi.fn()} />);
    const confirm = screen.getByRole('button', { name: 'Confirm order' });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: /Wolf/ }));
    expect(screen.getByRole('button', { name: /Wolf/ })).toHaveTextContent('1');
    expect(confirm).toBeDisabled();
  });

  it('takes a card back when it is clicked again, and starts over', () => {
    render(<LibraryOrderDialog cards={cards} onAnswer={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: /Wolf/ }));
    fireEvent.click(screen.getByRole('button', { name: /Wolf/ }));
    expect(screen.getByRole('button', { name: 'Start over' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: /Bear/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Start over' }));
    expect(screen.getByRole('button', { name: /Bear/ })).toHaveAttribute('aria-pressed', 'false');
  });
});
