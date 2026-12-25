import { act, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RevealedCard } from '../../generated/RevealedCard';
import { RevealedCardsOverlay } from './RevealedCardsOverlay';

const old: RevealedCard = { seq: 0, seat: 0, cardId: 'a', name: 'Test Forest' };
const fresh: RevealedCard = { seq: 1, seat: 1, cardId: 'b', name: 'Test Ogre' };

function overlay(cards: RevealedCard[]) {
  return (
    <RevealedCardsOverlay
      cards={cards}
      playerNames={['Ann', 'Bo']}
      pictureOf={(id) => `${id}.png`}
    />
  );
}

describe('RevealedCardsOverlay', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('shows the cards revealed after it opened, with who revealed them, and then clears', () => {
    const { rerender, container } = render(overlay([old]));
    expect(screen.queryByRole('status')).toBeNull();
    rerender(overlay([old, fresh]));
    expect(screen.getByRole('status')).toHaveTextContent('Bo reveals Test Ogre');
    expect(screen.getByRole('status')).not.toHaveTextContent('Test Forest');
    expect(container.querySelector('img')).toHaveAttribute('src', 'b.png');
    act(() => {
      vi.advanceTimersByTime(5000);
    });
    expect(screen.queryByRole('status')).toBeNull();
  });
});
