import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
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

describe('face-down tile', () => {
  it('shows a card back to the controller, who still has the face in the zoom', () => {
    const group = permanent(1, 'morpher', { faceDown: true });
    const { container } = render(
      <BattlefieldTile group={group} cardCache={cache} isSandbox={false} />,
    );
    expect(container.querySelector('.facedown-back')).not.toBeNull();
    expect(container.querySelector('.face img')).toBeNull();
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

  it('shows which doors are open, with no button on the tile', () => {
    const { container } = render(
      <BattlefieldTile group={room} cardCache={cache} isSandbox={false} />,
    );
    expect(screen.getByText('Open Test Hall')).toHaveClass('unlocked');
    expect(screen.getByText('Locked Test Cellar')).toHaveClass('locked');
    expect(container.querySelector('button')).toBeNull();
  });
});
