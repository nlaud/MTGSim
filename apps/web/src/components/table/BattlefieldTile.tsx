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
import { activeEffects, getGroupCardInfo } from './types';
import type { CardZoomHandler } from './types';

interface BattlefieldTileProps {
  group: GroupView | Group;
  cardCache: Record<string, CardDetail>;
  /** Token art printings, by `tokenArtKey`. */
  tokenArt?: Record<string, string | null> | undefined;
  isSandbox: boolean;
  isAttacking?: boolean | undefined;
  /** Picked as an attacker in the declaration that is not sent yet. */
  isDeclaredAttacker?: boolean | undefined;
  /** This tile is the picked part of a pile, which attacks or blocks once declared. */
  part?: 'attack' | 'block' | undefined;
  isTargetCandidate?: boolean | undefined;
  isLegalAttacker?: boolean | undefined;
  isLegalBlocker?: boolean | undefined;
  isSelectedBlocker?: boolean | undefined;
  isManaClickable?: boolean | undefined;
  onTileClick?: ((group: GroupView | Group) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
}

/**
 * Power and toughness, with damage marked this turn taken off the toughness and shown in red,
 * so a 3/3 with 2 damage reads 3/1 until the damage wears off (rule 514.2).
 */
function PowerToughness({ text, damage }: { text: string; damage: number }) {
  const [power, toughness] = text.split('/');
  const left = Number(toughness) - damage;
  if (damage <= 0 || power === undefined || !Number.isInteger(left)) {
    return <span className="pt">{text}</span>;
  }
  return (
    <span className="pt" title={`${damage.toString()} damage marked`}>
      {power}/<span className="pt-hurt">{left.toString()}</span>
    </span>
  );
}

export function BattlefieldTile({
  group,
  cardCache,
  tokenArt,
  isSandbox,
  isAttacking = false,
  isDeclaredAttacker = false,
  part,
  isTargetCandidate = false,
  isLegalAttacker = false,
  isLegalBlocker = false,
  isSelectedBlocker = false,
  isManaClickable = false,
  onTileClick,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
  onMoveClick,
}: BattlefieldTileProps) {
  const info = getGroupCardInfo(group, cardCache, tokenArt);
  // An attacker without vigilance taps as it is declared (rule 508.1f), so a picked one shows tapped.
  const tapped = group.state.tapped || (isDeclaredAttacker && !info.vigilance);
  const layers = getStackLayers(group.qty, MAX_STACKED_COPIES);
  const displayUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'display') : null;
  const artUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'art') : null;

  const handleMouseEnter = (e: MouseEvent<HTMLDivElement>) => {
    if (onHoverCard) {
      onHoverCard(displayUrl, e.currentTarget.getBoundingClientRect(), activeEffects(group, info));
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
    if (isSandbox) {
      if (onMoveClick) {
        onMoveClick(group, info.name, e.currentTarget.getBoundingClientRect());
      }
      return;
    }
    if (
      onTileClick &&
      (isTargetCandidate || isLegalAttacker || isLegalBlocker || isManaClickable || isAttacking)
    ) {
      onTileClick(group);
      return;
    }
  };

  // Like the deck view, a pile shows its count only when it holds more copies than it draws.
  const showCount = isCountGreaterThan(group.qty, MAX_STACKED_COPIES);

  const isClickable =
    isSandbox ||
    isTargetCandidate ||
    isLegalAttacker ||
    isLegalBlocker ||
    isManaClickable ||
    isAttacking;

  const classes = [
    'bf-tile',
    tapped ? 'tapped' : '',
    isAttacking || group.state.attacking !== null ? 'attacking' : '',
    isTargetCandidate ? 'target-legal' : '',
    isLegalAttacker ? 'legal-attacker' : '',
    isLegalBlocker ? 'legal-blocker' : '',
    isSelectedBlocker ? 'selected-blocker' : '',
    part === 'block' ? 'pending-block' : '',
    isManaClickable ? 'mana-clickable' : '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <div
      className={classes}
      data-group-id={group.id.toString()}
      data-part={part}
      data-card-id={group.state.kind?.kind === 'card' ? group.state.kind.value : undefined}
      data-zoom={displayUrl ?? undefined}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      onContextMenu={handleContextMenu}
      onClick={handleClick}
      role={isClickable ? 'button' : undefined}
      tabIndex={isClickable ? 0 : undefined}
      aria-label={`${formatQty(group.qty)} ${info.name}${tapped ? ', tapped' : ''}${isAttacking ? ', attacking' : ''}`}
      style={{ cursor: isClickable ? (isTargetCandidate ? 'crosshair' : 'pointer') : 'default' }}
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
          {info.powerToughness && (
            <PowerToughness text={info.powerToughness} damage={info.damage} />
          )}
        </div>
      </div>
    </div>
  );
}
