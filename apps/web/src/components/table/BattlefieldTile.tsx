import type { CSSProperties, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import {
  formatQty,
  getStackLayers,
  isCountGreaterThan,
  MAX_STACKED_COPIES,
} from '../cardStackUtils';
import { getGroupCardInfo } from './types';

interface BattlefieldTileProps {
  group: GroupView | Group;
  cardCache: Record<string, CardDetail>;
  isSandbox: boolean;
  onHoverCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
}

export function BattlefieldTile({
  group,
  cardCache,
  isSandbox,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
  onMoveClick,
}: BattlefieldTileProps) {
  const info = getGroupCardInfo(group, cardCache);
  const layers = getStackLayers(group.qty, MAX_STACKED_COPIES);
  const displayUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'display') : null;
  const artUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'art') : null;

  const handleMouseEnter = (e: MouseEvent<HTMLDivElement>) => {
    if (onHoverCard) {
      onHoverCard(displayUrl, e.currentTarget.getBoundingClientRect());
    }
  };

  const handleMouseLeave = () => {
    if (onLeaveCard) {
      onLeaveCard();
    }
  };

  const handleContextMenu = (e: MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (onContextMenuCard) {
      onContextMenuCard(displayUrl, e.currentTarget.getBoundingClientRect());
    }
  };

  const handleClick = (e: MouseEvent<HTMLDivElement>) => {
    if (isSandbox && onMoveClick) {
      onMoveClick(group, info.name, e.currentTarget.getBoundingClientRect());
    }
  };

  // Like the deck view, a pile shows its count only when it holds more copies than it draws.
  const showCount = isCountGreaterThan(group.qty, MAX_STACKED_COPIES);

  return (
    <div
      className={group.state.tapped ? 'bf-tile tapped' : 'bf-tile'}
      data-group-id={group.id.toString()}
      data-card-id={group.state.kind?.kind === 'card' ? group.state.kind.value : undefined}
      data-zoom={displayUrl ?? undefined}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      onContextMenu={handleContextMenu}
      onClick={handleClick}
      role={isSandbox ? 'button' : undefined}
      tabIndex={isSandbox ? 0 : undefined}
      aria-label={`${formatQty(group.qty)} ${info.name}${group.state.tapped ? ', tapped' : ''}`}
      style={{ cursor: isSandbox ? 'pointer' : 'default' }}
    >
      {showCount && <span className="count">x{formatQty(group.qty)}</span>}
      <div className="rot">
        {/* The copies behind the front card, deepest first. Each shows the art too. */}
        {Array.from({ length: layers - 1 }, (_, i) => layers - 1 - i).map((depth) => (
          <i
            key={depth}
            className="ly"
            aria-hidden="true"
            style={{ '--depth': depth } as CSSProperties}
          >
            {artUrl ? <img src={artUrl} alt="" /> : <span className="art-ph" />}
          </i>
        ))}
        <div className="face">
          {artUrl ? (
            <img src={artUrl} alt={info.name} />
          ) : (
            <div className="art-ph" aria-hidden="true">
              {info.name.slice(0, 1).toUpperCase()}
            </div>
          )}
          <div className="nm">{info.name}</div>
          {info.powerToughness && <span className="pt">{info.powerToughness}</span>}
        </div>
      </div>
    </div>
  );
}
