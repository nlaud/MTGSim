import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import { BattlefieldTile } from './BattlefieldTile';
import { tileBadges } from './tileBadges';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';
import type { ObjectViewState } from '../../generated/ObjectViewState';

function permanent(id: number, card: string, state: Partial<ObjectViewState> = {}) {
  return makeGroupView(id, {
    state: makeObjectViewState({ kind: { kind: 'card', value: card }, ...state }),
  });
}

const cache: Record<string, CardDetail> = {
  morpher: makeCardDetail('Test Morpher', { typeLine: 'Creature - Beast' }),
  hall: makeCardDetail('Test Hall', { typeLine: 'Enchantment - Room' }),
  leveler: makeCardDetail('Test Leveler', { typeLine: 'Creature - Beast' }),
};

describe('face-down permanents', () => {
  it('shows the turn-up cost to the controller who sees the card', () => {
    const group = permanent(1, 'morpher', {
      faceDown: true,
      turnUpCost: {
        generic: 1,
        green: 1,
        white: 0,
        blue: 0,
        black: 0,
        red: 0,
        colorless: 0,
        x: 0,
        hybrid: [],
        phyrexian: [],
        snow: 0,
      },
    });
    const badge = tileBadges(group).find((b) => b.kind === 'facedown');
    expect(badge?.text).toBe('Turn up {1}{G}');
  });

  it('shows a plain face-down badge when the viewer cannot turn it up', () => {
    const group = permanent(1, 'morpher', { faceDown: true });
    expect(tileBadges(group).find((b) => b.kind === 'facedown')?.text).toBe('Face down');
  });
});

describe('face-down tile', () => {
  it('shows a card back to the controller, who still has the face in the zoom', () => {
    const group = permanent(1, 'morpher', { faceDown: true });
    const { container } = render(
      <BattlefieldTile group={group} cardCache={cache} isSandbox={false} />,
    );
    expect(container.querySelector('.facedown-back')).not.toBeNull();
    expect(container.querySelector('.face img')).toBeNull();
    expect(container.querySelector('.facedown-eye')).not.toBeNull();
    expect(container.querySelector('.nm')?.textContent).toBe('Face-down 2/2');
  });

  it('shows only the back to another player', () => {
    const group = makeGroupView(2, {
      state: makeObjectViewState({ kind: null, faceDown: true }),
    });
    const { container } = render(
      <BattlefieldTile group={group} cardCache={cache} isSandbox={false} />,
    );
    expect(container.querySelector('.facedown-back')).not.toBeNull();
    expect(container.querySelector('.facedown-eye')).toBeNull();
  });
});

describe('level counters', () => {
  it('shows the level on the tile', () => {
    const group = permanent(1, 'leveler', { counters: { level: '3' } });
    expect(tileBadges(group).find((b) => b.kind === 'level')?.text).toBe('Level 3');
  });
});

describe('Room doors', () => {
  const room = permanent(1, 'hall', {
    unlocked: 1,
    doors: [
      { name: 'Test Hall', unlocked: true, cost: null },
      { name: 'Test Cellar', unlocked: false, cost: null },
    ],
  });

  it('unlocks a locked door with a click on it', () => {
    const onUnlockDoor = vi.fn();
    render(
      <BattlefieldTile
        group={room}
        cardCache={cache}
        isSandbox={false}
        unlockableDoors={[1]}
        onUnlockDoor={onUnlockDoor}
      />,
    );
    const locked = screen.getByRole('button', { name: /Locked Test Cellar/ });
    fireEvent.click(locked);
    expect(onUnlockDoor).toHaveBeenCalledWith(room, 1);
  });

  it('does not let an unlocked door be clicked', () => {
    render(<BattlefieldTile group={room} cardCache={cache} isSandbox={false} />);
    expect(screen.getByRole('button', { name: /Open Test Hall/ })).toBeDisabled();
  });
});
