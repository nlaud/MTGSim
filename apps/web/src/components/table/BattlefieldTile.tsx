import { useEffect, useLayoutEffect, useRef } from 'react';
import type { CSSProperties, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { DoorView } from '../../generated/DoorView';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import {
  formatQty,
  formatShortQty,
  getStackLayers,
  isCountGreaterThan,
  MAX_STACKED_COPIES,
} from '../cardStackUtils';
import { activeEffects, getGroupCardInfo, zoomUrls } from './types';
import { sectorName } from './boardPick';
import type { BoardPick } from './boardPick';
import { tileBadges } from './tileBadges';
import { formatManaCost } from './manaCost';
import { kindKey } from './zoneAnimation';
import { DivisionStepper } from './DivisionStepper';
import type { DivisionControl } from './DivisionStepper';
import type { CardPinHandler, CardZoomHandler, PendingPart } from './types';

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
  /** How many objects of this pile are picked for a cost on the board, if any. */
  pickedQty?: Qty | undefined;
  /** Which board pick is active, so picked badges can name a sector or party slot. */
  boardPickKind?: BoardPick['kind'] | undefined;
  isManaClickable?: boolean | undefined;
  /** This tile is a chosen target of a spell that divides an amount: its part and buttons. */
  division?: DivisionControl | undefined;
  /** The player can activate a non-mana ability of this permanent now. */
  canActivate?: boolean | undefined;
  /** The permanents with an ability to activate now, for the attachments under this one. */
  activatableIds?: readonly number[] | undefined;
  /**
   * The doors of this Room, by their index, that a click unlocks now, or that the player
   * picks for an effect that unlocks or locks a door.
   */
  pickableDoors?: readonly number[] | undefined;
  /**
   * What a click on a pickable door does: unlock it for its mana cost (a special action), or
   * pick it for an effect that unlocks or locks it.
   */
  doorAction?: DoorAction | undefined;
  /** A click on the half of a Room whose door is pickable. */
  onDoorClick?: ((group: GroupView | Group, door: number) => void) | undefined;
  /** The attacker being placed can attack this planeswalker or battle. */
  isAttackTarget?: boolean | undefined;
  /** Auras, Equipment and other permanents attached to this one, drawn tucked under it. */
  attachments?: readonly (GroupView | Group)[] | undefined;
  /** The ids of permanents that the spell or ability being cast can target. */
  legalTargetIds?: readonly number[] | undefined;
  /** `part` tells the picked part of a pile from the rest of it. */
  onTileClick?: ((group: GroupView | Group, part?: PendingPart) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: CardPinHandler | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
}

/** What a click on a door of a Room does: see `doorAction`. */
export type DoorAction = 'payToUnlock' | 'unlock' | 'lock';

const LOCK = (
  <svg className="bf-door-lock" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M5 7V5.2a3 3 0 0 1 6 0V7" />
    <rect x="3" y="7" width="10" height="7.5" rx="1.6" />
  </svg>
);

/**
 * The two halves of a Room on its tile, as its art shows them: the first door at the left and
 * the second at the right. A locked half is dark with a lock. A half that the player can pick
 * glows, and a click on it unlocks it (rules 709.5 and 116.2m), or picks it for an effect that
 * unlocks or locks a door (rule 709.5f). A click on any other part of the tile does what a
 * click on the permanent does.
 */
function RoomDoors({
  doors,
  pickable,
  action,
  onPick,
}: {
  doors: readonly DoorView[];
  pickable: readonly number[];
  action: DoorAction;
  onPick: (door: number) => void;
}) {
  return (
    <div className="bf-doors">
      {doors.map((door, index) => {
        const state = door.unlocked ? 'unlocked' : 'locked';
        const cost = door.cost ? formatManaCost(door.cost) : '{0}';
        if (!pickable.includes(index)) {
          return door.unlocked ? (
            <span key={door.name} className="bf-door unlocked" />
          ) : (
            <span
              key={door.name}
              className="bf-door locked"
              role="img"
              aria-label={`${door.name}: locked`}
              title={`${door.name}: locked. Unlocking it costs ${cost}.`}
            >
              {LOCK}
            </span>
          );
        }
        const label =
          action === 'payToUnlock'
            ? `Unlock ${door.name} for ${cost}`
            : `${action === 'lock' ? 'Lock' : 'Unlock'} ${door.name}`;
        return (
          <button
            key={door.name}
            type="button"
            className={`bf-door ${state} pickable`}
            aria-label={label}
            title={label}
            data-sound="confirm"
            onClick={(e) => {
              e.stopPropagation();
              onPick(index);
            }}
          >
            {LOCK}
          </button>
        );
      })}
    </div>
  );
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
  pickedQty,
  boardPickKind,
  isManaClickable = false,
  division,
  canActivate = false,
  activatableIds = [],
  pickableDoors = [],
  doorAction = 'payToUnlock',
  onDoorClick,
  isAttackTarget = false,
  attachments = [],
  legalTargetIds = [],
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
  const faceIndex = info.faceIndex ?? 0;
  const zoomSrcs = zoomUrls(info);
  const displayUrl = zoomSrcs[0] ?? null;
  // A face-down permanent always shows a card back on the table (rule 708.2a). Its controller
  // still gets the real card in the hover zoom, since the seat view only sends it to them.
  const faceDown = group.state.faceDown;
  const artUrl =
    !faceDown && info.printingId ? cardImageUrl(info.printingId, faceIndex, 'art') : null;

  const notes = activeEffects(group, info);
  // A tile that goes away under the pointer (a permanent turned face up, transformed or melded
  // is a new tile) gets no mouse leave, so it closes its zoom as it goes.
  const hoveredRef = useRef(false);
  const leaveRef = useRef(onLeaveCard);
  useEffect(() => {
    leaveRef.current = onLeaveCard;
  }, [onLeaveCard]);
  useEffect(
    () => () => {
      if (hoveredRef.current) leaveRef.current?.();
    },
    [],
  );

  const handleMouseEnter = (e: MouseEvent<HTMLDivElement>) => {
    hoveredRef.current = true;
    if (onHoverCard && zoomSrcs.length > 0) {
      onHoverCard(zoomSrcs, e.currentTarget.getBoundingClientRect(), notes);
    }
  };

  const handleMouseLeave = () => {
    hoveredRef.current = false;
    if (onLeaveCard) {
      onLeaveCard();
    }
  };

  const handleContextMenu = (e: MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (onContextMenuCard) {
      onContextMenuCard(zoomSrcs, e.currentTarget.getBoundingClientRect(), notes, group);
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

  /** The zoom follows the pointer between the tile and an attachment tucked under it. */
  const showHostZoom = () => {
    if (onHoverCard && (zoomSrcs.length > 0 || notes.length > 0)) {
      onHoverCard(zoomSrcs, rootRef.current?.getBoundingClientRect() ?? null, notes);
    }
  };

  // A pile shows its count badge whenever it holds more than one copy.
  const showCount = isCountGreaterThan(group.qty, 1);
  // The cards of a merged permanent below the topmost one (rule 731.2).
  const mergedParts = 'merged' in group.state ? group.state.merged : [];

  const isClickable =
    isSandbox ||
    isTargetCandidate ||
    isLegalAttacker ||
    isLegalBlocker ||
    isManaClickable ||
    isAttackTarget ||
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
    pickedQty !== undefined ? 'picked' : '',
    division ? 'has-division' : '',
    part?.role === 'block' ? 'pending-block' : '',
    isManaClickable ? 'mana-clickable' : '',
    canActivate ? 'can-activate' : '',
    group.state.faceDown ? 'face-down' : '',
    'flipped' in group.state && group.state.flipped ? 'flipped' : '',
    isAttackTarget ? 'attack-target' : '',
    attachments.length > 0 || mergedParts.length > 0 ? 'has-attachments' : '',
    mergedParts.length > 0 ? 'merged' : '',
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
      data-engaged={
        group.state.attacking !== null || group.state.blocking !== null ? 'true' : undefined
      }
      data-kind={kindKey(group.state.kind)}
      data-qty={group.qty}
      data-attachments={attachments.length > 0 ? attachments.length : undefined}
      data-merged={mergedParts.length > 0 ? mergedParts.length + 1 : undefined}
      data-card-id={group.state.kind?.kind === 'card' ? group.state.kind.value : undefined}
      data-zoom={displayUrl ?? undefined}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
      onContextMenu={handleContextMenu}
      onClick={handleClick}
      role={isClickable ? 'button' : undefined}
      tabIndex={isClickable ? 0 : undefined}
      aria-label={`${formatQty(group.qty)} ${faceDown ? 'Face-down card' : info.name}${tapped ? ', tapped' : ''}${isAttacking ? ', attacking' : ''}`}
      style={
        {
          cursor: isClickable
            ? isTargetCandidate || isAttackTarget
              ? 'crosshair'
              : 'pointer'
            : 'default',
          '--att-n': attachments.length + mergedParts.length,
        } as CSSProperties
      }
    >
      {division && <DivisionStepper control={division} />}
      {showCount && (
        <span className="count" title={`${formatQty(group.qty)} copies`}>
          x{formatShortQty(group.qty)}
        </span>
      )}
      <div className="rot">
        {(attachments.length > 0 || mergedParts.length > 0) && (
          <div className="bf-attachments">
            {attachments.map((attached, index) => (
              <AttachedStrip
                key={attached.id}
                group={attached}
                index={index}
                hostName={info.name}
                cardCache={cardCache}
                tokenArt={tokenArt}
                isSandbox={isSandbox}
                isTargetCandidate={legalTargetIds.includes(attached.id)}
                canActivate={activatableIds.includes(attached.id)}
                onTileClick={onTileClick}
                onMoveClick={onMoveClick}
                onHoverCard={onHoverCard}
                onHostHover={showHostZoom}
              />
            ))}
            {mergedParts.map((part, index) => (
              <MergedStrip
                key={`${index.toString()}-${part.kind === 'card' ? part.value : 'token'}`}
                group={group}
                part={part}
                index={attachments.length + index}
                cardCache={cardCache}
                tokenArt={tokenArt}
                onHoverCard={onHoverCard}
                onHostHover={showHostZoom}
              />
            ))}
          </div>
        )}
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
          {faceDown ? (
            <div className="facedown-back" aria-hidden="true" />
          ) : artUrl ? (
            <img src={artUrl} alt={info.name} />
          ) : (
            <div className="art-ph" aria-hidden="true">
              {info.name.slice(0, 1).toUpperCase()}
            </div>
          )}
          <div className="nm">{faceDown ? 'Face-down 2/2' : info.name}</div>
          {'doors' in group.state && group.state.doors.length > 0 && (
            <RoomDoors
              doors={group.state.doors}
              pickable={pickableDoors}
              action={doorAction}
              onPick={(door) => onDoorClick?.(group, door)}
            />
          )}
          <div className="bf-badges">
            {group.state.counters.loyalty && (
              <span
                className="badge badge-loyalty"
                title={`Loyalty: ${group.state.counters.loyalty}`}
              >
                Loyalty {group.state.counters.loyalty}
              </span>
            )}
            {tileBadges(group).map((badge) => (
              <span key={badge.kind} className={`badge badge-${badge.kind}`} title={badge.title}>
                {badge.text}
              </span>
            ))}
            {pickedQty !== undefined &&
              (boardPickKind === 'sector' ? (
                <span
                  className="badge badge-picked"
                  title={`Sector ${sectorName(Number(pickedQty) - 1)}`}
                >
                  {sectorName(Number(pickedQty) - 1)}
                </span>
              ) : boardPickKind === 'party' ? (
                <span className="badge badge-picked" title={`${formatQty(pickedQty)} in party`}>
                  {group.qty === '1' ? 'In party' : `${formatQty(pickedQty)} in party`}
                </span>
              ) : (
                group.qty !== '1' && (
                  <span className="badge badge-picked" title={`${formatQty(pickedQty)} chosen`}>
                    {formatQty(pickedQty)} chosen
                  </span>
                )
              ))}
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
        </div>
      </div>
    </div>
  );
}

interface MergedStripProps {
  group: GroupView | Group;
  /** The component of the merged permanent that this strip stands for. */
  part: NonNullable<GroupView['state']['kind']>;
  index: number;
  cardCache: Record<string, CardDetail>;
  tokenArt?: Record<string, string | null> | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  /** Puts the zoom back on the host when the pointer leaves the strip. */
  onHostHover: () => void;
}

/**
 * A card of a merged permanent below the topmost card, drawn as a strip of its art and name
 * under the tile, so the stack of cards shows on the table (rule 731.2).
 */
function MergedStrip({
  group,
  part,
  index,
  cardCache,
  tokenArt,
  onHoverCard,
  onHostHover,
}: MergedStripProps) {
  const component = { ...group, state: { ...group.state, kind: part } } as GroupView | Group;
  const info = getGroupCardInfo(component, cardCache, tokenArt);
  const zoomSrcs = zoomUrls(info);
  const artUrl = info.printingId ? cardImageUrl(info.printingId, info.faceIndex ?? 0, 'art') : null;
  return (
    <div
      className="bf-attach bf-merged-part"
      style={{ '--i': index } as CSSProperties}
      data-merged-part={info.name}
      title={`${info.name}, merged into this permanent`}
      aria-label={`${info.name}, merged into this permanent`}
      onMouseEnter={(e) => {
        if (zoomSrcs.length > 0) {
          onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect(), []);
        }
      }}
      onMouseLeave={onHostHover}
    >
      {artUrl ? <img src={artUrl} alt="" /> : <span className="art-ph" aria-hidden="true" />}
      <span className="bf-attach-name">{info.name}</span>
    </div>
  );
}

interface AttachedStripProps {
  group: GroupView | Group;
  index: number;
  hostName: string;
  cardCache: Record<string, CardDetail>;
  tokenArt?: Record<string, string | null> | undefined;
  isSandbox: boolean;
  isTargetCandidate: boolean;
  canActivate: boolean;
  onTileClick?: ((group: GroupView | Group, part?: PendingPart) => void) | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  /** Puts the zoom back on the host when the pointer leaves the strip. */
  onHostHover: () => void;
}

/**
 * An Aura, Equipment or other permanent tucked under its host: a strip of its art and name
 * that shows below the host. A pile of them shows its count. Hovering it outlines the host.
 */
function AttachedStrip({
  group,
  index,
  hostName,
  cardCache,
  tokenArt,
  isSandbox,
  isTargetCandidate,
  canActivate,
  onTileClick,
  onMoveClick,
  onHoverCard,
  onHostHover,
}: AttachedStripProps) {
  const info = getGroupCardInfo(group, cardCache, tokenArt);
  const attachedFace = info.faceIndex ?? 0;
  const zoomSrcs = zoomUrls(info);
  const artUrl = info.printingId ? cardImageUrl(info.printingId, attachedFace, 'art') : null;
  const pile = group.qty !== '1';
  const activate = (e: MouseEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (isSandbox) {
      onMoveClick?.(group, info.name, e.currentTarget.getBoundingClientRect());
    } else {
      onTileClick?.(group);
    }
  };
  return (
    <div
      className={[
        'bf-attach',
        isTargetCandidate ? 'target-legal' : '',
        canActivate ? 'can-activate' : '',
      ]
        .filter(Boolean)
        .join(' ')}
      style={{ '--i': index } as CSSProperties}
      data-group-id={group.id.toString()}
      data-attached-to={group.state.attachedTo ?? undefined}
      data-qty={group.qty}
      role="button"
      tabIndex={0}
      title={`${info.name}, attached to ${hostName}`}
      aria-label={`${formatQty(group.qty)} ${info.name}, attached to ${hostName}`}
      onClick={activate}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          e.stopPropagation();
          onTileClick?.(group);
        }
      }}
      onMouseEnter={(e) => {
        if (zoomSrcs.length > 0) {
          onHoverCard?.(
            zoomSrcs,
            e.currentTarget.getBoundingClientRect(),
            activeEffects(group, info),
          );
        }
      }}
      onMouseLeave={onHostHover}
    >
      {artUrl ? <img src={artUrl} alt="" /> : <span className="art-ph" aria-hidden="true" />}
      <span className="bf-attach-name">{info.name}</span>
      {pile && <span className="bf-attach-count">x{formatQty(group.qty)}</span>}
    </div>
  );
}
