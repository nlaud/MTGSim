import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { LibraryPickDialog } from './LibraryPickDialog';

const cards = [
  { groupId: 1, cardId: 'a', name: 'Test Plains', selectable: true },
  { groupId: 2, cardId: 'b', name: 'Test Rock', selectable: false },
];

describe('LibraryPickDialog', () => {
  it('lets a player choose a selectable card and confirms', () => {
    const onAnswer = vi.fn();
    render(
      <LibraryPickDialog
        purpose={{
          kind: 'search',
          dest: 'hand',
          tapped: false,
          reveal: true,
          shuffle: true,
        }}
        cards={cards}
        min={0}
        max={1}
        description="basic land card"
        onAnswer={onAnswer}
      />,
    );
    expect(screen.getByRole('button', { name: /Test Rock/ })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Fail to find' })).toBeEnabled();
    fireEvent.click(screen.getByRole('button', { name: /Test Plains/ }));
    expect(screen.getByText('1 / 1 chosen')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onAnswer).toHaveBeenCalledWith([1]);
  });

  it('requires choosing at least min cards when min is positive', () => {
    const onAnswer = vi.fn();
    render(
      <LibraryPickDialog
        purpose={{
          kind: 'look',
          chosenTo: 'hand',
          restTo: 'bottomAnyOrder',
          reveal: false,
          revealAll: false,
          faceDown: false,
        }}
        cards={cards}
        min={1}
        max={1}
        onAnswer={onAnswer}
      />,
    );
    expect(screen.getByRole('button', { name: 'Confirm' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: /Test Plains/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onAnswer).toHaveBeenCalledWith([1]);
  });
});
