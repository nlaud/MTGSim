import { useState } from 'react';
import type { CSSProperties, ReactNode } from 'react';
import { cardImageUrl } from '../../api';
import type { DungeonView } from '../../generated/DungeonView';
import type { DungeonArt } from './dungeonArt';
import { chooseableRooms, dungeonLayout } from './dungeonRooms';

const ROOMY_ROWS = 5.4;

export interface DungeonFaceProps {
  dungeon: DungeonView;
  texts?: readonly (string | null)[] | undefined;
  mini?: boolean | undefined;
  pickable?: readonly number[] | undefined;
  onPick?: ((room: number) => void) | undefined;
  art?: DungeonArt | null | undefined;
}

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

function UnsupportedNote() {
  return (
    <span className="dungeon-room-gap" title={UNSUPPORTED}>
      Not supported yet
    </span>
  );
}

function roomLabel(name: string, text: string | null, works: boolean): string {
  const said = text ? `${name}: ${text}` : name;
  return works ? said : `${said} (not supported yet)`;
}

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

function DrawnDungeon({ dungeon, texts, mini = false, pickable = [], onPick }: DungeonFaceProps) {
  const layout = dungeonLayout(dungeon);
  const gridStyle: CSSProperties = {
    gridTemplateColumns: layout.columns.map((w) => `${w.toFixed(4)}fr`).join(' '),
    gridTemplateRows: `repeat(${layout.rows.toString()}, auto)`,
  };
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
  art?: DungeonArt | null | undefined;
  choice: { dungeon: number; options: readonly number[] } | null;
  onChooseRoom: (room: number) => void;
  onHover?: ((dungeon: DungeonView, rect: DOMRect) => void) | undefined;
  onLeave?: (() => void) | undefined;
}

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
