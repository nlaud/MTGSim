import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { SecondBar } from './SecondBar';

describe('SecondBar', () => {
  it('renders turn number and active player', () => {
    render(
      <SecondBar
        turnNumber={3}
        activePlayer={0}
        playerCount={2}
        playerNames={['Ava', 'Ben']}
        phase="preCombatMain"
        step="preCombatMain"
        pov={0}
        onPovChange={vi.fn()}
      />,
    );

    expect(screen.getByText('Turn 3 - Ava')).toBeInTheDocument();
  });

  it('marks current phase and expands beginning steps', () => {
    render(
      <SecondBar
        turnNumber={1}
        activePlayer={0}
        playerCount={2}
        phase="beginning"
        step="upkeep"
        pov={0}
        onPovChange={vi.fn()}
      />,
    );

    const beginningPhase = screen.getByText('Beginning');
    expect(beginningPhase).toHaveClass('on');
    expect(screen.getByText('Untap')).toBeInTheDocument();
    expect(screen.getByText('Upkeep')).toHaveClass('now');
    expect(screen.getByText('Draw')).toBeInTheDocument();
  });

  it('shows whether it is day or night', () => {
    const { rerender } = render(
      <SecondBar
        turnNumber={1}
        activePlayer={0}
        playerCount={2}
        phase="preCombatMain"
        step="preCombatMain"
        pov={0}
        onPovChange={vi.fn()}
      />,
    );
    expect(screen.queryByRole('status', { name: /It is/ })).not.toBeInTheDocument();
    rerender(
      <SecondBar
        turnNumber={1}
        activePlayer={0}
        playerCount={2}
        phase="preCombatMain"
        step="preCombatMain"
        pov={0}
        onPovChange={vi.fn()}
        dayNight="night"
      />,
    );
    expect(screen.getByRole('status', { name: 'It is night' })).toHaveTextContent('Night');
  });

  it('does not expand steps during main phases', () => {
    render(
      <SecondBar
        turnNumber={2}
        activePlayer={1}
        playerCount={2}
        phase="preCombatMain"
        step="preCombatMain"
        pov={1}
        onPovChange={vi.fn()}
      />,
    );

    expect(screen.getByText('Main 1')).toHaveClass('on');
    expect(screen.queryByText('Untap')).not.toBeInTheDocument();
    expect(screen.queryByText('Upkeep')).not.toBeInTheDocument();
  });

  it('handles POV changes including Sandbox', () => {
    const handlePovChange = vi.fn();
    render(
      <SecondBar
        turnNumber={1}
        activePlayer={0}
        playerCount={2}
        playerNames={['Ava', 'Ben']}
        phase="preCombatMain"
        step="preCombatMain"
        pov={0}
        onPovChange={handlePovChange}
      />,
    );

    const select = screen.getByRole('combobox', { name: /point of view/i });
    expect(select).toBeInTheDocument();

    fireEvent.change(select, { target: { value: '1' } });
    expect(handlePovChange).toHaveBeenCalledWith(1);

    fireEvent.change(select, { target: { value: 'sandbox' } });
    expect(handlePovChange).toHaveBeenCalledWith('sandbox');
  });

  it('renders Mulligans when turnNumber is 0 or less', () => {
    render(
      <SecondBar
        turnNumber={0}
        activePlayer={0}
        playerCount={2}
        playerNames={['Ava', 'Ben']}
        phase="beginning"
        step="untap"
        pov={0}
        onPovChange={vi.fn()}
      />,
    );

    expect(screen.getByText('Mulligans')).toBeInTheDocument();
  });

  it('hides POV control when hidePov is true', () => {
    render(
      <SecondBar
        turnNumber={1}
        activePlayer={0}
        playerCount={2}
        playerNames={['Ava', 'Ben']}
        phase="preCombatMain"
        step="preCombatMain"
        pov={0}
        onPovChange={vi.fn()}
        hidePov
      />,
    );

    expect(screen.queryByRole('combobox', { name: /point of view/i })).not.toBeInTheDocument();
  });
});
