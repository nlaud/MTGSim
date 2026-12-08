import { useState } from 'react';
import type { DungeonView } from '../../generated/DungeonView';
import { chooseableRooms, roomDepths } from './dungeonRooms';

export interface SeatDungeonProps {
  dungeon: DungeonView;
  /** The room choice that waits for this dungeon, if any. */
  choice: { dungeon: number; options: readonly number[] } | null;
  onChooseRoom: (room: number) => void;
}

/**
 * A dungeon card of the command zone: a small chip in the seat header that opens the card with
 * its rooms. The room of the venture marker is highlighted, and when the player must pick the
 * next room, the rooms they may move into are buttons on the card (rule 309.5a).
 */
export function SeatDungeon({ dungeon, choice, onChooseRoom }: SeatDungeonProps) {
  const [open, setOpen] = useState(false);
  const options = chooseableRooms(dungeon, choice);
  const choosing = options.length > 0;
  const shown = open || choosing;
  const depths = roomDepths(dungeon);
  const here = dungeon.rooms[dungeon.room];
  return (
    <div className="seat-dungeon" data-dungeon={dungeon.cardId}>
      <button
        type="button"
        className="dungeon-chip"
        aria-expanded={shown}
        title={`${dungeon.name}: ${here?.name ?? ''}`}
        onClick={() => {
          setOpen(!open);
        }}
      >
        <span className="dungeon-chip-name">{dungeon.name}</span>
        <span className="dungeon-chip-room">{here?.name}</span>
      </button>
      {shown && (
        <div className="dungeon-card" role="group" aria-label={dungeon.name}>
          <b className="dungeon-title">{dungeon.name}</b>
          <ol className="dungeon-rooms">
            {dungeon.rooms.map((room, index) => {
              const current = index === dungeon.room;
              const pickable = options.includes(index);
              const className = [
                'dungeon-room',
                current ? 'current' : '',
                pickable ? 'pickable target-legal' : '',
              ]
                .filter(Boolean)
                .join(' ');
              const arrows = room.exits
                .map((exit) => dungeon.rooms[exit]?.name)
                .filter(Boolean)
                .join(', ');
              return (
                <li
                  key={index}
                  style={{ marginLeft: `${((depths[index] ?? 0) * 10).toString()}px` }}
                >
                  {pickable ? (
                    <button
                      type="button"
                      className={className}
                      data-room={index}
                      onClick={() => {
                        onChooseRoom(index);
                      }}
                    >
                      {room.name}
                    </button>
                  ) : (
                    <span
                      className={className}
                      data-room={index}
                      aria-current={current ? 'step' : undefined}
                    >
                      {room.name}
                    </span>
                  )}
                  {arrows && <span className="dungeon-arrows">{`to ${arrows}`}</span>}
                  {!room.works && (
                    <span
                      className="dungeon-room-gap"
                      title="The ability of this room is not supported yet, so it does nothing"
                    >
                      not supported
                    </span>
                  )}
                </li>
              );
            })}
          </ol>
        </div>
      )}
    </div>
  );
}
