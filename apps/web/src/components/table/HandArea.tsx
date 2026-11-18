import { useState } from 'react';
import type { MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import { CardStack } from '../CardStack';
import { formatQty, isCountGreaterThan, MAX_STACKED_COPIES } from '../cardStackUtils';
import { playableLandIds } from './priority';
import { getGroupCardInfo } from './types';

interface HandAreaProps {
  seatName?: string;
  hand: (GroupView | Group)[] | null;
  cardCache: Record<string, CardDetail>;
  decisionRequest: DecisionRequest | null;
  canAct: boolean;
  onPlayLand: (groupId: GroupId) => void;
  onKeep: () => void;
  onMulligan: () => void;
  onConfirmBottom: (cardIds: GroupId[]) => void;
  onConfirmDiscard: (cardIds: GroupId[]) => void;
  onHoverCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
}

/** How far each copy behind the front card of a hand pile shows above it. */
const HAND_STEP_PX = 6;

export function HandArea({
  seatName = 'Seat 1',
  hand,
  cardCache,
  decisionRequest,
  canAct,
  onPlayLand,
  onKeep,
  onMulligan,
  onConfirmBottom,
  onConfirmDiscard,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: HandAreaProps) {
  // Map of groupId -> count selected for bottom / discard
  const [selectedPicks, setSelectedPicks] = useState<Record<number, number>>({});

  const isMulligan = canAct && decisionRequest?.kind === 'mulligan';
  const isLondon = canAct && decisionRequest?.kind === 'londonMulliganBottom';
  const isDiscard = canAct && decisionRequest?.kind === 'discardToHandSize';
  const isPriority = canAct && decisionRequest?.kind === 'priority';

  const neededPickCount = isLondon ? decisionRequest.count : isDiscard ? decisionRequest.count : 0;

  const totalSelectedCount = Object.values(selectedPicks).reduce((a, b) => a + b, 0);

  const togglePick = (groupId: number, maxQtyStr: string) => {
    const current = selectedPicks[groupId] ?? 0;
    const parsed = parseInt(maxQtyStr, 10);
    const maxQty = isNaN(parsed) ? 1 : parsed;

    if (current > 0) {
      if (current - 1 === 0) {
        const rest: Record<number, number> = {};
        for (const [idStr, cnt] of Object.entries(selectedPicks)) {
          const id = parseInt(idStr, 10);
          if (id !== groupId) {
            rest[id] = cnt;
          }
        }
        setSelectedPicks(rest);
      } else {
        setSelectedPicks({ ...selectedPicks, [groupId]: current - 1 });
      }
    } else {
      if (totalSelectedCount < neededPickCount && current < maxQty) {
        setSelectedPicks({ ...selectedPicks, [groupId]: current + 1 });
      }
    }
  };

  const handleConfirmPicks = () => {
    const ids: GroupId[] = [];
    for (const [gidStr, count] of Object.entries(selectedPicks)) {
      const gid = parseInt(gidStr, 10);
      for (let i = 0; i < count; i++) {
        ids.push(gid);
      }
    }
    if (isLondon) {
      onConfirmBottom(ids);
      setSelectedPicks({});
    } else if (isDiscard) {
      onConfirmDiscard(ids);
      setSelectedPicks({});
    }
  };

  const legalLands = isPriority ? playableLandIds(decisionRequest) : [];

  return (
    <div className="hand-wrapper">
      {/* Action controls next to hand if mulligan/bottom/discard */}
      {(isMulligan || isLondon || isDiscard) && (
        <div className="hand-controls" aria-label="Decision controls">
          {isMulligan && (
            <div className="mulligan-controls">
              <span className="mulligan-info">
                {seatName}: Keep opening hand?
                {decisionRequest.mulliganCount > 0
                  ? ` (Mulligan: ${decisionRequest.mulliganCount.toString()})`
                  : ''}
              </span>
              <button type="button" className="btn-keep" onClick={onKeep}>
                Keep
              </button>
              <button type="button" className="btn-mulligan" onClick={onMulligan}>
                Mulligan
              </button>
            </div>
          )}

          {isLondon && (
            <div className="bottom-controls">
              <span className="pick-info">
                Put {decisionRequest.count.toString()} card
                {decisionRequest.count > 1 ? 's' : ''} on bottom ({totalSelectedCount.toString()}/
                {decisionRequest.count.toString()})
              </span>
              <button
                type="button"
                className="btn-confirm"
                disabled={totalSelectedCount !== neededPickCount}
                onClick={handleConfirmPicks}
              >
                Confirm
              </button>
            </div>
          )}

          {isDiscard && (
            <div className="discard-controls">
              <span className="pick-info">
                Discard {decisionRequest.count.toString()} card
                {decisionRequest.count > 1 ? 's' : ''} ({totalSelectedCount.toString()}/
                {decisionRequest.count.toString()})
              </span>
              <button
                type="button"
                className="btn-confirm"
                disabled={totalSelectedCount !== neededPickCount}
                onClick={handleConfirmPicks}
              >
                Confirm
              </button>
            </div>
          )}
        </div>
      )}

      {/* Hand Cards */}
      <div className="hand" aria-label="Your hand">
        {!hand || hand.length === 0 ? (
          <div className="empty-hand">Empty hand</div>
        ) : (
          hand.map((group) => {
            const info = getGroupCardInfo(group, cardCache);
            const isPlayableLand = legalLands.includes(group.id);
            const isPickable =
              (isLondon && decisionRequest.cards.includes(group.id)) ||
              (isDiscard && decisionRequest.cards.includes(group.id));
            const pickCount = selectedPicks[group.id] ?? 0;

            const displayUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'display') : null;
            const gridUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'grid') : null;

            const handleMouseEnter = (e: MouseEvent<HTMLDivElement>) => {
              if (displayUrl && onHoverCard) {
                onHoverCard(displayUrl, e.currentTarget.getBoundingClientRect());
              }
            };

            const handleContextMenu = (e: MouseEvent<HTMLDivElement>) => {
              e.preventDefault();
              if (displayUrl && onContextMenuCard) {
                onContextMenuCard(displayUrl, e.currentTarget.getBoundingClientRect());
              }
            };

            const handleCardClick = () => {
              if (isPlayableLand) {
                onPlayLand(group.id);
              } else if (isPickable) {
                togglePick(group.id, group.qty);
              }
            };

            const cardClasses = [
              'hand-card',
              isPlayableLand ? 'playable' : '',
              pickCount > 0 ? 'selected-pick' : '',
              isPickable ? 'pickable' : '',
            ]
              .filter(Boolean)
              .join(' ');

            return (
              <div
                key={group.id}
                className={cardClasses}
                data-group-id={group.id.toString()}
                data-zoom={displayUrl ?? undefined}
                onMouseEnter={handleMouseEnter}
                onMouseLeave={onLeaveCard}
                onContextMenu={handleContextMenu}
                onClick={handleCardClick}
                role={isPlayableLand || isPickable ? 'button' : undefined}
                tabIndex={isPlayableLand || isPickable ? 0 : undefined}
                aria-label={`${formatQty(group.qty)} ${info.name}${isPlayableLand ? ' (click to play land)' : ''}${pickCount > 0 ? ` (${pickCount.toString()} selected)` : ''}`}
              >
                <CardStack
                  count={group.qty}
                  stepPx={HAND_STEP_PX}
                  front={
                    gridUrl ? (
                      <img src={gridUrl} alt={info.name} className="hand-img" />
                    ) : (
                      <div className="hand-card-fallback">{info.name}</div>
                    )
                  }
                  countBadge={
                    isCountGreaterThan(group.qty, MAX_STACKED_COPIES) ? (
                      <span className="count">x{formatQty(group.qty)}</span>
                    ) : null
                  }
                  renderBack={() =>
                    gridUrl ? (
                      <img src={gridUrl} alt="" className="hand-img" />
                    ) : (
                      <div className="hand-img-back" aria-hidden="true" />
                    )
                  }
                />
                {pickCount > 0 && <span className="pick-badge">✓ {pickCount.toString()}</span>}
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
