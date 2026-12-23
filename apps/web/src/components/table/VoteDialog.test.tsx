import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { VoteDialog } from './VoteDialog';

describe('VoteDialog', () => {
  it('shows votes cast so far and submits the chosen option index', () => {
    const onAnswer = vi.fn();
    render(
      <VoteDialog
        sourceName="Test Council"
        text="Starting with you, each player votes for grace or wrath."
        options={['grace', 'wrath']}
        votesSoFar={[[0, 'grace']]}
        seatName={(seat) => `Seat ${(seat + 1).toString()}`}
        onAnswer={onAnswer}
      />,
    );

    expect(screen.getByText('Vote: Test Council')).toBeInTheDocument();
    expect(screen.getByText('Seat 1')).toBeInTheDocument();
    expect(screen.getAllByText('grace')).toHaveLength(2);
    fireEvent.click(screen.getByRole('button', { name: 'wrath' }));
    expect(onAnswer).toHaveBeenCalledWith(1);
    expect(screen.queryByRole('button', { name: "Don't vote again" })).toBeNull();
  });

  it('lets a player decline an additional vote', () => {
    const onAnswer = vi.fn();
    render(
      <VoteDialog
        sourceName="Test Council"
        text=""
        options={['grace', 'wrath']}
        optional
        votesSoFar={[[0, 'grace']]}
        seatName={(seat) => `Seat ${(seat + 1).toString()}`}
        onAnswer={onAnswer}
      />,
    );

    expect(screen.getByText('You may vote one more time.')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: "Don't vote again" }));
    expect(onAnswer).toHaveBeenCalledWith(null);
  });
});
