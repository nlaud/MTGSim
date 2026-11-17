import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { PassPriorityControl } from './PassPriorityControl';

describe('PassPriorityControl', () => {
  it('names the seat with priority and passes on click', () => {
    const onPass = vi.fn();
    render(<PassPriorityControl priorityPlayerName="Seat 2" canPass onPass={onPass} />);
    expect(screen.getByText('Seat 2 has priority')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Pass priority' }));
    expect(onPass).toHaveBeenCalledOnce();
  });

  it('names the seat that must decide and offers to view the table as that seat', () => {
    const onView = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        waitingFor="Seat 3"
        onViewWaitingSeat={onView}
      />,
    );
    expect(screen.getByText('Waiting for Seat 3')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Pass priority' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'View as Seat 3' }));
    expect(onView).toHaveBeenCalledOnce();
  });

  it('says the game is over', () => {
    render(
      <PassPriorityControl priorityPlayerName={null} canPass={false} onPass={vi.fn()} gameOver />,
    );
    expect(screen.getByText('Game over')).toBeInTheDocument();
  });
});
