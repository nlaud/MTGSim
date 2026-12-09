import { useState } from 'react';
import type { CSSProperties, ReactNode } from 'react';
import { cardImageUrl } from '../../api';
import type { DungeonView } from '../../generated/DungeonView';
import type { DungeonArt } from './dungeonArt';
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
  /** The printed card, shown instead of the drawn one while its image loads. */
  art?: DungeonArt | null | undefined;
}

/**
 * A dungeon card: its printed image with the venture marker and the rooms to pick on it, or,
 * for a dungeon with no image, the card drawn from its rooms.
 */
export function DungeonFace(props: DungeonFaceProps) {
  const [failed, setFailed] = useState<string | null>(null);
  const { art } = props;
  if (art && failed !== art.printingId) {
    return (
      <PrintedDungeon
        {...props}
        art={art}
        onError={() => {
          setFailed(art.printingId);
        }}
      />
    );
  }
  return <DrawnDungeon {...props} />;
}

/** One room on a dungeon card: a button while the player may move into it, else a box. */
function Room({
  index,
  className,
  style,
  current,
  canPick,
  label,
  onPick,
  children,
}: {
  index: number;
  className: string;
  style: CSSProperties;
  current: boolean;
  canPick: boolean;
  label?: string | undefined;
  onPick?: ((room: number) => void) | undefined;
  children: ReactNode;
}) {
  return canPick ? (
    <button
      type="button"
      className={className}
      style={style}
      data-room={index}
      aria-label={label}
      title={label}
      onClick={() => {
        onPick?.(index);
      }}
    >
      {children}
    </button>
  ) : (
    <div
      className={className}
      style={style}
      data-room={index}
      role={label ? 'img' : undefined}
      aria-label={label}
      title={label}
      aria-current={current ? 'step' : undefined}
    >
      {children}
    </div>
  );
}

function roomClass(current: boolean, canPick: boolean, works: boolean, base: string): string {
  return [
    base,
    current ? 'current' : '',
    canPick ? 'pickable target-legal' : '',
    works ? '' : 'unsupported',
  ]
    .filter(Boolean)
    .join(' ');
}

const UNSUPPORTED = 'The ability of this room is not supported yet, so it does nothing';

/** The note on a room whose ability the engine cannot do yet. */
function UnsupportedNote() {
  return (
    <span className="dungeon-room-gap" title={UNSUPPORTED}>
      Not supported yet
    </span>
  );
}

/** What a room on the printed card says to a screen reader and in its tooltip. */
function roomLabel(name: string, text: string | null, works: boolean): string {
  const said = text ? `${name}: ${text}` : name;
  return works ? said : `${said} (not supported yet)`;
}

/**
 * The printed dungeon card, with the venture marker on the room it is in and, while the player
 * picks the next room, the rooms they may move into lit up as buttons on the card (rule 309.5a).
 */
function PrintedDungeon({
  dungeon,
  texts,
  mini = false,
  pickable = [],
  onPick,
  art,
  onError,
}: DungeonFaceProps & { art: DungeonArt; onError: () => void }) {
  const src = cardImageUrl(art.printingId, 0, mini ? 'grid' : 'display');
  return (
    <div
      className={mini ? 'dungeon-face printed mini' : 'dungeon-face printed'}
      aria-hidden={mini || undefined}
    >
      <img
        className="dungeon-face-image"
        src={src}
        alt={mini ? '' : dungeon.name}
        draggable={false}
        onError={onError}
      />
      {dungeon.rooms.map((room, index) => {
        const box = art.boxes[index];
        if (!box) return null;
        const [left, top, right, bottom] = box;
        const current = index === dungeon.room;
        const canPick = pickable.includes(index);
        const style: CSSProperties = {
          left: `${left.toString()}%`,
          top: `${top.toString()}%`,
          width: `${(right - left).toFixed(2)}%`,
          height: `${(bottom - top).toFixed(2)}%`,
        };
        const text = texts?.[index] ?? null;
        return (
          <Room
            key={index}
            index={index}
            className={roomClass(current, canPick, room.works, 'dungeon-spot')}
            style={style}
            current={current}
            canPick={canPick}
            label={mini ? undefined : roomLabel(room.name, text, room.works)}
            onPick={onPick}
          >
            {!room.works && !mini && (
              <span className="dungeon-spot-gap" title={UNSUPPORTED} aria-label={UNSUPPORTED}>
                !
              </span>
            )}
            {current && <span className="dungeon-marker" aria-hidden="true" />}
          </Room>
        );
      })}
    </div>
  );
}

/**
 * A dungeon card drawn from its rooms, laid out the way the card prints them, with a dot on the
 * room of the venture marker (rule 309.4). The rooms the player may move into are buttons.
 */
function DrawnDungeon({ dungeon, texts, mini = false, pickable = [], onPick }: DungeonFaceProps) {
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
            const style: CSSProperties = {
              gridRow: `${place.row.toString()} / span ${place.rowSpan.toString()}`,
              gridColumn: `${place.colStart.toString()} / ${place.colEnd.toString()}`,
            };
            const text = texts?.[index] ?? null;
            return (
              <Room
                key={index}
                index={index}
                className={roomClass(current, canPick, room.works, 'dungeon-room')}
                style={style}
                current={current}
                canPick={canPick}
                onPick={onPick}
              >
                {!mini && <span className="dungeon-room-name">{room.name}</span>}
                {text && !mini && <span className="dungeon-room-text">{text}</span>}
                {!room.works && !mini && <UnsupportedNote />}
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
              </Room>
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
  /** The printed card, when the dungeon has one. */
  art?: DungeonArt | null | undefined;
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
  art,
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
        <DungeonFace dungeon={dungeon} art={art} mini />
      </button>
      {shown && (
        <div className="dungeon-card" role="group" aria-label={dungeon.name}>
          <DungeonFace
            dungeon={dungeon}
            texts={texts}
            art={art}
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
