import { useState } from 'react';
import type { CSSProperties } from 'react';
import type { DungeonView } from '../../generated/DungeonView';
import { chooseableRooms, dungeonLayout } from './dungeonRooms';

/** The most rows a dungeon card holds with its text at full size. */
const ROOMY_ROWS = 5.4;

export interface DungeonFaceProps {
  dungeon: DungeonView;
  /** The printed text of each room's ability, when the card's text is known. */
  texts?: readonly (string | null)[] | undefined;
  /** A small copy, for the seat header: the rooms and the marker, with no text. */
  mini?: boolean | undefined;
  /** The rooms the player may move the venture marker into now. */
  pickable?: readonly number[] | undefined;
  onPick?: ((room: number) => void) | undefined;
}

/**
 * A dungeon card drawn from its rooms, laid out the way the card prints them, with a dot on the
 * room of the venture marker (rule 309.4). The rooms the player may move into are buttons.
 */
export function DungeonFace({
  dungeon,
  texts,
  mini = false,
  pickable = [],
  onPick,
}: DungeonFaceProps) {
  const layout = dungeonLayout(dungeon);
  const gridStyle: CSSProperties = {
    gridTemplateColumns: layout.columns.map((w) => `${w.toFixed(4)}fr`).join(' '),
    gridTemplateRows: `repeat(${layout.rows.toString()}, auto)`,
  };
  // A dungeon of many rows prints its text smaller, so every room keeps its text in view.
  const cardStyle = {
    '--dungeon-scale': Math.min(1, ROOMY_ROWS / layout.rows).toFixed(3),
  } as CSSProperties;
  return (
    <div className={mini ? 'dungeon-face mini' : 'dungeon-face'} aria-hidden={mini || undefined}>
      <div className="dungeon-face-card" style={cardStyle}>
        <div className="dungeon-face-title">{dungeon.name}</div>
        <div className="dungeon-face-rooms" style={gridStyle}>
          {dungeon.rooms.map((room, index) => {
            const place = layout.places[index];
            if (!place) return null;
            const current = index === dungeon.room;
            const canPick = pickable.includes(index);
            const className = [
              'dungeon-room',
              current ? 'current' : '',
              canPick ? 'pickable target-legal' : '',
              room.works ? '' : 'unsupported',
            ]
              .filter(Boolean)
              .join(' ');
            const style: CSSProperties = {
              gridRow: `${place.row.toString()} / span ${place.rowSpan.toString()}`,
              gridColumn: `${place.colStart.toString()} / ${place.colEnd.toString()}`,
            };
            const text = texts?.[index] ?? null;
            const body = (
              <>
                {!mini && <span className="dungeon-room-name">{room.name}</span>}
                {text && !mini && <span className="dungeon-room-text">{text}</span>}
                {!room.works && !mini && (
                  <span
                    className="dungeon-room-gap"
                    title="The ability of this room is not supported yet, so it does nothing"
                  >
                    Not supported yet
                  </span>
                )}
                {!mini &&
                  place.exitAt.map((at, k) => (
                    <span
                      key={k}
                      className="dungeon-exit"
                      aria-hidden="true"
                      style={{ left: `${(at * 100).toFixed(2)}%` }}
                    />
                  ))}
                {current && <span className="dungeon-marker" aria-hidden="true" />}
              </>
            );
            return canPick ? (
              <button
                key={index}
                type="button"
                className={className}
                style={style}
                data-room={index}
                onClick={() => {
                  onPick?.(index);
                }}
              >
                {body}
              </button>
            ) : (
              <div
                key={index}
                className={className}
                style={style}
                data-room={index}
                aria-current={current ? 'step' : undefined}
              >
                {body}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export interface SeatDungeonProps {
  dungeon: DungeonView;
  texts?: readonly (string | null)[] | undefined;
  /** The room choice that waits for this dungeon, if any. */
  choice: { dungeon: number; options: readonly number[] } | null;
  onChooseRoom: (room: number) => void;
  /** Shows the large card where the zoom of any card shows. */
  onHover?: ((dungeon: DungeonView, rect: DOMRect) => void) | undefined;
  onLeave?: (() => void) | undefined;
}

/**
 * A dungeon card of the command zone: a small copy of the card in the seat header, with the
 * marker on its room. The pointer on it shows the large card, and a click opens the large card
 * beside it. While the player picks the next room, the large card stays open and the rooms
 * they may move into are buttons on it (rule 309.5a).
 */
export function SeatDungeon({
  dungeon,
  texts,
  choice,
  onChooseRoom,
  onHover,
  onLeave,
}: SeatDungeonProps) {
  const [open, setOpen] = useState(false);
  const options = chooseableRooms(dungeon, choice);
  const shown = open || options.length > 0;
  const here = dungeon.rooms[dungeon.room]?.name ?? '';
  return (
    <div className="seat-dungeon" data-dungeon={dungeon.cardId}>
      <button
        type="button"
        className="dungeon-badge"
        aria-expanded={shown}
        aria-label={`${dungeon.name}, the venture marker is in ${here}`}
        title={`${dungeon.name}: ${here}`}
        onMouseEnter={(e) => {
          if (!shown) onHover?.(dungeon, e.currentTarget.getBoundingClientRect());
        }}
        onMouseLeave={() => onLeave?.()}
        onClick={() => {
          onLeave?.();
          setOpen(!open);
        }}
      >
        <DungeonFace dungeon={dungeon} mini />
      </button>
      {shown && (
        <div className="dungeon-card" role="group" aria-label={dungeon.name}>
          <DungeonFace
            dungeon={dungeon}
            texts={texts}
            pickable={options}
            onPick={(room) => {
              setOpen(false);
              onChooseRoom(room);
            }}
          />
        </div>
      )}
    </div>
  );
}
