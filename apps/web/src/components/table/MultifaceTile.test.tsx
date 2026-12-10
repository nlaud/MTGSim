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

  it('darkens the locked half with a lock and puts no text or button on the tile', () => {
    const { container } = render(
      <BattlefieldTile group={room} cardCache={cache} isSandbox={false} />,
    );
    const halves = container.querySelectorAll('.bf-door');
    expect(halves).toHaveLength(2);
    expect(halves[0]).toHaveClass('unlocked');
    expect(screen.getByRole('img', { name: 'Test Cellar: locked' })).toHaveClass('locked');
    expect(container.querySelector('.bf-doors')?.textContent).toBe('');
    expect(container.querySelector('button')).toBeNull();
  });

  it('is named after its unlocked halves', () => {
    const open = permanent(2, 'hall', {
      doors: [
        { name: 'Test Hall', unlocked: true, cost: null },
        { name: 'Test Cellar', unlocked: true, cost: null },
      ],
    });
    const { container } = render(
      <BattlefieldTile group={open} cardCache={cache} isSandbox={false} />,
    );
    expect(container.querySelector('.nm')?.textContent).toBe('Test Hall // Test Cellar');
  });

  it('unlocks a half that can be unlocked now with a click on it', () => {
    const picked: number[] = [];
    const tileClicks: number[] = [];
    render(
      <BattlefieldTile
        group={room}
        cardCache={cache}
        isSandbox={false}
        pickableDoors={[1]}
        onDoorClick={(_group, door) => picked.push(door)}
        onTileClick={(group) => tileClicks.push(group.id)}
      />,
    );
    screen.getByRole('button', { name: 'Unlock Test Cellar for {0}' }).click();
    expect(picked).toEqual([1]);
    expect(tileClicks).toEqual([]);
  });

  it('picks an unlocked half for an effect that locks a door', () => {
    const picked: number[] = [];
    render(
      <BattlefieldTile
        group={room}
        cardCache={cache}
        isSandbox={false}
        pickableDoors={[0]}
        doorAction="lock"
        onDoorClick={(_group, door) => picked.push(door)}
      />,
    );
    screen.getByRole('button', { name: 'Lock Test Hall' }).click();
    expect(picked).toEqual([0]);
  });
});
