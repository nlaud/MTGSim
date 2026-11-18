import { useState } from 'react';
import type { CSSProperties, SyntheticEvent } from 'react';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';
import { BattlefieldTile } from './BattlefieldTile';
import { LibraryGraveyardPiles } from './LibraryGraveyardPiles';
import { getGroupCardInfo } from './types';

interface SeatBattlefieldProps {
  seatIndex: number;
  seatName: string;
  life: Qty;
  handCount: Qty;
  isViewer: boolean;
  isSandbox: boolean;
  battlefield: (GroupView | Group)[];
  libraryCount: Qty;
  graveyard: (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  onSetLife?: ((seat: number, newLife: string) => void) | undefined;
  onHoverCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
}

export function SeatBattlefield({
  seatIndex,
  seatName,
  life,
  handCount,
  isViewer,
  isSandbox,
  battlefield,
  libraryCount,
  graveyard,
  cardCache,
  onSetLife,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
  onMoveClick,
}: SeatBattlefieldProps) {
  const [editingLife, setEditingLife] = useState(false);
  const [lifeInput, setLifeInput] = useState(life);

  // Filter permanents controlled by this seat
  const seatPermanents = battlefield.filter((g) => g.state.controller === seatIndex);

  // Group permanents into Creatures, Lands, Others
  const creatures: (GroupView | Group)[] = [];
  const lands: (GroupView | Group)[] = [];
  const others: (GroupView | Group)[] = [];

  for (const group of seatPermanents) {
    const info = getGroupCardInfo(group, cardCache);
    if (info.isCreature) {
      creatures.push(group);
    } else if (info.isLand) {
      lands.push(group);
    } else {
      others.push(group);
    }
  }

  const handleLifeSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (onSetLife) {
      onSetLife(seatIndex, lifeInput);
    }
    setEditingLife(false);
  };

  const whoHeader = (
    <div className="who" aria-label={`${seatName} information`}>
      <b>{seatName}</b>
      {isSandbox && editingLife ? (
        <form onSubmit={handleLifeSubmit} className="life-form">
          <input
            type="text"
            className="life-input"
            value={lifeInput}
            onChange={(e) => {
              setLifeInput(e.target.value);
            }}
            autoFocus
            aria-label={`Set life for ${seatName}`}
          />
          <button type="submit" className="life-btn">
            Set
          </button>
        </form>
      ) : (
        <span
          className={isSandbox ? 'life editable' : 'life'}
          onClick={() => {
            if (isSandbox) {
              setLifeInput(life);
              setEditingLife(true);
            }
          }}
          title={isSandbox ? 'Click to edit life' : undefined}
          aria-label={`Life: ${formatQty(life)}`}
        >
          {formatQty(life)}
        </span>
      )}
      {!isViewer && <span className="hand-count">Hand {formatQty(handCount)}</span>}
    </div>
  );

  const creaturesLane = (
    <div className="lane creature-lane">
      <div className="row" data-row="creatures">
        {creatures.map((g) => (
          <BattlefieldTile
            key={g.id.toString()}
            group={g}
            cardCache={cardCache}
            isSandbox={isSandbox}
            onHoverCard={onHoverCard}
            onLeaveCard={onLeaveCard}
            onContextMenuCard={onContextMenuCard}
            onMoveClick={onMoveClick}
          />
        ))}
      </div>
    </div>
  );

  const edgeLane = (
    <div className="lane edge-lane">
      <div className="row lands-row" data-row="lands">
        {lands.map((g) => (
          <BattlefieldTile
            key={g.id.toString()}
            group={g}
            cardCache={cardCache}
            isSandbox={isSandbox}
            onHoverCard={onHoverCard}
            onLeaveCard={onLeaveCard}
            onContextMenuCard={onContextMenuCard}
            onMoveClick={onMoveClick}
          />
        ))}
      </div>
      <div className="row end others-row" data-row="others">
        {others.map((g) => (
          <BattlefieldTile
            key={g.id.toString()}
            group={g}
            cardCache={cardCache}
            isSandbox={isSandbox}
            onHoverCard={onHoverCard}
            onLeaveCard={onLeaveCard}
            onContextMenuCard={onContextMenuCard}
            onMoveClick={onMoveClick}
          />
        ))}
      </div>
    </div>
  );

  return (
    <div
      className={isViewer ? 'seat viewer-seat' : 'seat opponent-seat'}
      data-seat={seatIndex.toString()}
      id={`seat-${seatIndex.toString()}`}
      style={{ '--vt-seat': `seat-${seatIndex.toString()}` } as CSSProperties}
      aria-label={`${seatName} battlefield`}
    >
      {/* For opponent seats, who is at top */}
      {!isViewer && whoHeader}

      <div className="lanes">
        {/* For opponent: edge lane (lands) is top, creature lane is bottom (nearest middle) */}
        {!isViewer && edgeLane}
        {!isViewer && creaturesLane}

        {/* For viewer: creature lane is top (nearest middle), edge lane (lands) is bottom */}
        {isViewer && creaturesLane}
        {isViewer && edgeLane}
      </div>

      <LibraryGraveyardPiles
        seatName={seatName}
        libraryCount={libraryCount}
        graveyard={graveyard}
        cardCache={cardCache}
        onHoverCard={onHoverCard}
        onLeaveCard={onLeaveCard}
        onContextMenuCard={onContextMenuCard}
      />

      {/* For viewer seat, who is at bottom */}
      {isViewer && whoHeader}
    </div>
  );
}
