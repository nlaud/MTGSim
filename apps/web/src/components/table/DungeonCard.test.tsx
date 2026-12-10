import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { DungeonView } from '../../generated/DungeonView';
import { SeatDungeon } from './DungeonCard';
import { chooseableRooms, dungeonLayout, roomDepths, roomTexts } from './dungeonRooms';
import { DungeonChoiceDialog } from './DungeonChoiceDialog';

const dungeon: DungeonView = {
  group: 7,
  owner: 0,
  cardId: 'test-crypt',
  name: 'Test Crypt',
  room: 0,
  rooms: [
    { name: 'Test Entry', exits: [1, 2], works: true },
    { name: 'Test Hall', exits: [3], works: true },
    { name: 'Test Vault', exits: [3], works: true },
    { name: 'Test Pit', exits: [], works: true },
  ],
};

/** A dungeon whose right room skips a row, so it stands as tall as two rooms. */
const tallRoom: DungeonView = {
  ...dungeon,
  rooms: [
    { name: 'Test Gate', exits: [1, 2], works: true },
    { name: 'Test Stair', exits: [3], works: true },
    { name: 'Test Shaft', exits: [4], works: true },
    { name: 'Test Ledge', exits: [4], works: true },
    { name: 'Test Floor', exits: [], works: true },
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

describe('dungeonLayout', () => {
  it('puts the rooms of a row side by side, each under the room that leads to it', () => {
    const layout = dungeonLayout(dungeon);
    expect(layout.rows).toBe(3);
    expect(layout.columns).toEqual([0.5, 0.5]);
    expect(layout.places.map((p) => [p.row, p.colStart, p.colEnd])).toEqual([
      [1, 1, 3],
      [2, 1, 2],
      [2, 2, 3],
      [3, 1, 3],
    ]);
    // The arrows of the top room leave its bottom edge over each room they lead to.
    expect(layout.places[0]?.exitAt).toEqual([0.25, 0.75]);
  });

  it('stands a room that skips a row as tall as the rooms beside it', () => {
    const layout = dungeonLayout(tallRoom);
    expect(layout.rows).toBe(4);
    const shaft = layout.places[2];
    expect([shaft?.row, shaft?.rowSpan, shaft?.colStart]).toEqual([2, 2, 2]);
    // The room under the left room keeps to the left, beside the tall room.
    const ledge = layout.places[3];
    expect([ledge?.row, ledge?.colStart, ledge?.colEnd]).toEqual([3, 1, 2]);
  });

  it('puts three rooms of a row in the order of the rooms that lead to them', () => {
    const layout = dungeonLayout({
      ...dungeon,
      rooms: [
        { name: 'A', exits: [1, 2], works: true },
        { name: 'B', exits: [3, 4], works: true },
        { name: 'C', exits: [4, 5], works: true },
        { name: 'D', exits: [], works: true },
        { name: 'E', exits: [], works: true },
        { name: 'F', exits: [], works: true },
      ],
    });
    const starts = layout.places.slice(3).map((p) => p.colStart);
    expect(starts[0]).toBeLessThan(starts[1] ?? 0);
    expect(starts[1]).toBeLessThan(starts[2] ?? 0);
  });
});

describe('roomTexts', () => {
  it('reads the ability of each room from the card text, with or without its arrows', () => {
    const text = [
      'Test Entry -> Test Hall, Test Vault: You gain 1 life.',
      'Test Hall — Scry 1. (Leads to: Test Pit)',
      'Test Vault - Draw a card.',
    ].join('\n');
    expect(roomTexts(dungeon, text)).toEqual(['You gain 1 life.', 'Scry 1.', 'Draw a card.', null]);
  });
});

describe('SeatDungeon', () => {
  it('shows a small copy with the marker, and opens the large card on a click', () => {
    const { container } = render(
      <SeatDungeon
        dungeon={dungeon}
        texts={['You gain 1 life.', null, null, null]}
        choice={null}
        onChooseRoom={vi.fn()}
      />,
    );
    const badge = screen.getByRole('button', {
      name: 'Test Crypt, the venture marker is in Test Entry',
    });
    expect(container.querySelector('.dungeon-face.mini .current .dungeon-marker')).not.toBeNull();
    expect(screen.queryByRole('group', { name: 'Test Crypt' })).toBeNull();
    fireEvent.click(badge);
    const card = screen.getByRole('group', { name: 'Test Crypt' });
    const current = within(card).getByText('Test Entry').closest('.dungeon-room');
    expect(current).toHaveClass('current');
    expect(current).toHaveTextContent('You gain 1 life.');
    expect(within(card).getByText('Test Hall').closest('.dungeon-room')).not.toHaveClass('current');
  });

  it('shows the large card while a room is chosen and answers a click on the next room', () => {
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

  it('shows the large card in the zoom when the pointer is on the small copy', () => {
    const onHover = vi.fn();
    const onLeave = vi.fn();
    render(
      <SeatDungeon
        dungeon={dungeon}
        choice={null}
        onChooseRoom={vi.fn()}
        onHover={onHover}
        onLeave={onLeave}
      />,
    );
    const badge = screen.getByRole('button', { name: /Test Crypt/ });
    fireEvent.mouseEnter(badge);
    expect(onHover).toHaveBeenCalledWith(dungeon, expect.anything());
    fireEvent.mouseLeave(badge);
    expect(onLeave).toHaveBeenCalled();
  });

  it('marks only the room whose ability does nothing', () => {
    const rooms = dungeon.rooms.map((room, index) => ({ ...room, works: index !== 1 }));
    render(<SeatDungeon dungeon={{ ...dungeon, rooms }} choice={null} onChooseRoom={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: /Test Crypt/ }));
    expect(screen.getAllByText('Not supported yet')).toHaveLength(1);
    expect(screen.getByText('Not supported yet').closest('.dungeon-room')).toHaveTextContent(
      'Test Hall',
    );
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

describe('the printed dungeon card', () => {
  const art = {
    printingId: 'crypt-printing',
    boxes: [
      [10, 15, 90, 30],
      [10, 32, 49, 60],
      [51, 32, 90, 60],
      [10, 62, 90, 88],
    ] as const,
  };

  it('shows the card image with the marker on the box of its room', () => {
    const { container } = render(
      <SeatDungeon
        dungeon={{ ...dungeon, room: 2 }}
        art={art}
        choice={null}
        onChooseRoom={vi.fn()}
      />,
    );
    const badge = container.querySelector('.dungeon-badge');
    expect(badge?.querySelector('img')?.getAttribute('src')).toContain(
      '/api/images/crypt-printing/0/grid',
    );
    const current = badge?.querySelector('.dungeon-spot.current');
    expect(current).toHaveAttribute('data-room', '2');
    expect(current?.querySelector('.dungeon-marker')).not.toBeNull();
    expect(current).toHaveStyle({ left: '51%', top: '32%' });
  });

  it('lights up the rooms the player may move into as buttons on the card', () => {
    const onChooseRoom = vi.fn();
    render(
      <SeatDungeon
        dungeon={dungeon}
        texts={['You gain 1 life.', 'You gain 2 life.', 'You gain 3 life.', null]}
        art={art}
        choice={{ dungeon: 7, options: [1, 2] }}
        onChooseRoom={onChooseRoom}
      />,
    );
    const card = screen.getByRole('group', { name: 'Test Crypt' });
    expect(within(card).getByRole('img', { name: 'Test Crypt' })).toBeInTheDocument();
    fireEvent.click(within(card).getByRole('button', { name: 'Test Vault: You gain 3 life.' }));
    expect(onChooseRoom).toHaveBeenCalledWith(2);
    expect(within(card).queryByRole('button', { name: /Test Pit/ })).toBeNull();
  });

  it('draws the card from its rooms when the image does not load', () => {
    const { container } = render(
      <SeatDungeon dungeon={dungeon} art={art} choice={null} onChooseRoom={vi.fn()} />,
    );
    const img = container.querySelector('.dungeon-badge img');
    expect(img).not.toBeNull();
    if (img) fireEvent.error(img);
    expect(container.querySelector('.dungeon-badge img')).toBeNull();
    expect(container.querySelector('.dungeon-badge .dungeon-room.current')).not.toBeNull();
  });
});
