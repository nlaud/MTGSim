import { useLayoutEffect, useRef } from 'react';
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
import { kindKey } from './zoneAnimation';
import type { CardZoomHandler, PendingPart } from './types';

/** How long the picked part of a pile takes to slide out of it. */
export const SPLIT_DURATION_MS = 320;

interface BattlefieldTileProps {
  group: GroupView | Group;
  cardCache: Record<string, CardDetail>;
  /** Token art printings, by `tokenArtKey`. */
  tokenArt?: Record<string, string | null> | undefined;
  isSandbox: boolean;
  isAttacking?: boolean | undefined;
  /** Picked as an attacker in the declaration that is not sent yet. */
  isDeclaredAttacker?: boolean | undefined;
  /** This tile is a picked part of a pile: it attacks or blocks, or a block took it. */
  part?: PendingPart | undefined;
  isTargetCandidate?: boolean | undefined;
  isLegalAttacker?: boolean | undefined;
  isLegalBlocker?: boolean | undefined;
  isSelectedBlocker?: boolean | undefined;
  isManaClickable?: boolean | undefined;
  /** `part` tells the picked part of a pile from the rest of it. */
  onTileClick?: ((group: GroupView | Group, part?: PendingPart) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrl: string | null, targetRect: DOMRect | null) => void) | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
  onInspectWhy?: ((group: GroupView | Group) => void) | undefined;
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
  onInspectWhy,
}: BattlefieldTileProps) {
  const info = getGroupCardInfo(group, cardCache, tokenArt);
  // An attacker without vigilance taps as it is declared (rule 508.1f), so a picked one shows tapped.
  const tapped = group.state.tapped || (isDeclaredAttacker && !info.vigilance);
  const layers = getStackLayers(group.qty, MAX_STACKED_COPIES);
  const faceIndex = info.faceIndex ?? 0;
  const displayUrl = info.printingId ? cardImageUrl(info.printingId, faceIndex, 'display') : null;
  const artUrl = info.printingId ? cardImageUrl(info.printingId, faceIndex, 'art') : null;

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
    if (onTileClick) {
      onTileClick(group, part);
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
    isAttacking ||
    Boolean(onTileClick);

  // The picked part of a pile slides out of the pile when it appears, so it is clear where
  // it came from.
  const rootRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = rootRef.current;
    if (!part || !el) return;
    const rest = el.parentElement?.querySelector<HTMLElement>(
      `.bf-tile[data-group-id="${group.id.toString()}"]:not([data-part])`,
    );
    if (!rest) return;
    const timing = { duration: SPLIT_DURATION_MS, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' };
    // A picked attacker turns as it leaves the untapped pile, rather than appear turned.
    const rot = el.querySelector<HTMLElement>('.rot');
    const restRot = rest.querySelector<HTMLElement>('.rot');
    if (rot && restRot) {
      const turn = (r: HTMLElement) => {
        const value = getComputedStyle(r).rotate;
        return value === 'none' ? '0deg' : value;
      };
      const start = turn(restRot);
      const end = turn(rot);
      if (start !== end) rot.animate([{ rotate: start }, { rotate: end }], timing);
    }
    const from = rest.getBoundingClientRect();
    const to = el.getBoundingClientRect();
    const dx = from.left - to.left;
    const dy = from.top - to.top;
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;
    el.animate(
      [{ translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px` }, { translate: '0 0' }],
      timing,
    );
    // Only the part's first appearance slides; a new count keeps it in place.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [part?.key]);

  const classes = [
    'bf-tile',
    tapped ? 'tapped' : '',
    isAttacking || group.state.attacking !== null ? 'attacking' : '',
    isTargetCandidate ? 'target-legal' : '',
    isLegalAttacker ? 'legal-attacker' : '',
    isLegalBlocker ? 'legal-blocker' : '',
    isSelectedBlocker ? 'selected-blocker' : '',
    part?.role === 'block' ? 'pending-block' : '',
    isManaClickable ? 'mana-clickable' : '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <div
      ref={rootRef}
      className={classes}
      data-group-id={group.id.toString()}
      data-part={part?.role}
      data-part-key={part?.key}
      data-kind={kindKey(group.state.kind)}
      data-qty={group.qty}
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
          <div className="bf-badges">
            {group.state.counters.loyalty && (
              <span
                className="badge badge-loyalty"
                title={`Loyalty: ${group.state.counters.loyalty}`}
              >
                [{group.state.counters.loyalty}]
              </span>
            )}
            {group.state.counters.p1P1 && (
              <span
                className="badge badge-counter badge-plus"
                title={`+1/+1 counters: ${group.state.counters.p1P1}`}
              >
                +{group.state.counters.p1P1}
              </span>
            )}
            {group.state.counters.m1M1 && (
              <span
                className="badge badge-counter badge-minus"
                title={`-1/-1 counters: ${group.state.counters.m1M1}`}
              >
                -{group.state.counters.m1M1}
              </span>
            )}
          </div>
          {info.powerToughness && (
            <PowerToughness text={info.powerToughness} damage={info.damage} />
          )}
          <button
            type="button"
            className="why-btn"
            title="Inspect layer trace (Why?)"
            aria-label={`Inspect layer trace for ${info.name}`}
            onClick={(e) => {
              e.stopPropagation();
              onInspectWhy?.(group);
            }}
          >
            Why?
          </button>
        </div>
      </div>
    </div>
  );
}
