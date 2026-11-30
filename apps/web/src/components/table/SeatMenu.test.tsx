import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { SeatMenu } from './SeatMenu';

describe('SeatMenu', () => {
  it('opens menu, toggles always move, and triggers concede', () => {
    const onToggleAlwaysMove = vi.fn();
    const onConcede = vi.fn();

    render(
      <SeatMenu
        seatName="Seat 1"
        hasCommander={true}
        alwaysMoveToCommandZone={false}
        onToggleAlwaysMove={onToggleAlwaysMove}
        onConcede={onConcede}
      />,
    );

    const menuButton = screen.getByRole('button', { name: 'Menu for Seat 1' });
    expect(menuButton).toHaveAttribute('aria-expanded', 'false');

    // Click to open
    fireEvent.click(menuButton);
    expect(menuButton).toHaveAttribute('aria-expanded', 'true');

    const alwaysItem = screen.getByRole('menuitemcheckbox', {
      name: 'Always move it to the command zone',
    });
    expect(alwaysItem).toHaveAttribute('aria-checked', 'false');
    fireEvent.click(alwaysItem);
    expect(onToggleAlwaysMove).toHaveBeenCalledTimes(1);

    const concedeItem = screen.getByRole('menuitem', { name: 'Concede' });
    fireEvent.click(concedeItem);
    expect(onConcede).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('hides commander options when seat has no commander', () => {
    render(
      <SeatMenu
        seatName="Seat 2"
        hasCommander={false}
        alwaysMoveToCommandZone={false}
        onToggleAlwaysMove={vi.fn()}
        onConcede={vi.fn()}
      />,
    );

    const menuButton = screen.getByRole('button', { name: 'Menu for Seat 2' });
    fireEvent.click(menuButton);

    expect(screen.queryByRole('menuitemcheckbox')).not.toBeInTheDocument();
    expect(screen.getByRole('menuitem', { name: 'Concede' })).toBeInTheDocument();
  });
});
