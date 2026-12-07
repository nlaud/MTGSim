import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { DungeonView } from '../../generated/DungeonView';
import { SeatDungeon } from './DungeonCard';
import { chooseableRooms, roomDepths } from './dungeonRooms';
import { DungeonChoiceDialog } from './DungeonChoiceDialog';

const dungeon: DungeonView = {
  group: 7,
  owner: 0,
  cardId: 'test-crypt',
  name: 'Test Crypt',
  room: 0,
  rooms: [
    { name: 'Test Entry', exits: [1, 2] },
    { name: 'Test Hall', exits: [3] },
    { name: 'Test Vault', exits: [3] },
    { name: 'Test Pit', exits: [] },
  ],
};

describe('roomDepths', () => {
  it('puts each room one level under the deepest room that leads to it', () => {
    expect(roomDepths(dungeon)).toEqual([0, 1, 1, 2]);
  });
});

describe('chooseableRooms', () => {
  it('lists the rooms of the dungeon that waits for the choice, and none for another', () => {
    expect(chooseableRooms(dungeon, { dungeon: 7, options: [1, 2] })).toEqual([1, 2]);
    expect(chooseableRooms(dungeon, { dungeon: 8, options: [1, 2] })).toEqual([]);
    expect(chooseableRooms(dungeon, null)).toEqual([]);
  });
});

describe('SeatDungeon', () => {
  it('opens the card from its chip and lights the room of the marker', () => {
    render(<SeatDungeon dungeon={dungeon} choice={null} onChooseRoom={vi.fn()} />);
    expect(screen.queryByRole('group', { name: 'Test Crypt' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Test Crypt/ }));
    expect(screen.getByRole('group', { name: 'Test Crypt' })).toBeInTheDocument();
    expect(screen.getByText('Test Entry', { selector: '.dungeon-room' })).toHaveClass('current');
    expect(screen.getByText('Test Hall', { selector: '.dungeon-room' })).not.toHaveClass('current');
  });

  it('shows the card while a room is chosen and answers a click on the next room', () => {
    const onChooseRoom = vi.fn();
    render(
      <SeatDungeon
        dungeon={dungeon}
        choice={{ dungeon: 7, options: [1, 2] }}
        onChooseRoom={onChooseRoom}
      />,
    );
    expect(screen.getByRole('button', { name: 'Test Hall' })).toHaveClass('pickable');
    expect(screen.queryByRole('button', { name: 'Test Pit' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Test Vault' }));
    expect(onChooseRoom).toHaveBeenCalledWith(2);
  });
});

describe('DungeonChoiceDialog', () => {
  it('answers with the card id of the dungeon clicked', () => {
    const onAnswer = vi.fn();
    render(
      <DungeonChoiceDialog
        options={[
          { cardId: 'a', name: 'Test Crypt' },
          { cardId: 'b', name: 'Test Maze' },
        ]}
        onAnswer={onAnswer}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Test Maze' }));
    expect(onAnswer).toHaveBeenCalledWith('b');
  });
});
