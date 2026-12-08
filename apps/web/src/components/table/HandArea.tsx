import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import { formatQty } from '../cardStackUtils';
import { castBlockText, NO_PRIORITY_TEXT } from './castBlock';
import { HandCardDialog, type HandCardAction } from './HandCardDialog';
import { groupIdOfKey } from './handOrder';
import { playableLandIds, specialActions } from './priority';
import { useHandDrag } from './useHandDrag';
import { getGroupCardInfo, zoomUrls } from './types';
import { kindKey } from './zoneAnimation';

/** How long the reason a card cannot be cast stays over the hand. */
const NOTE_MS = 3500;

/** How long the hand stays folded after a card leaves it, while the card lands. */
const HAND_REST_MS = 700;

/** Cards picked in hand for a choice, and the confirm that the pass control shows for it. */
export interface HandPick {
  /** The right number of cards is picked. */
  ready: boolean;
  confirm: () => void;
}

interface HandAreaProps {
  /** The seat whose hand this is, so cards can fly in and out of it. */
  seat?: number | undefined;
  /**
   * Called when a choice of cards in hand starts, changes or ends (null), so the pass control
   * can show its Confirm button where Pass priority usually is.
   */
  onPickChange?: ((pick: HandPick | null) => void) | undefined;
  seatName?: string;
  /** Where the seat plays in turn order, such as "1st, on the play", shown with the mulligan choice. */
  turnOrder?: string | undefined;
  hand: (GroupView | Group)[] | null;
  /**
   * The order of the cards, one key per card (see handOrder.ts). Null when the hand is
   * too big to show card by card: then each group shows once with its count.
   */
  order: string[] | null;
  /** The player dragged the cards into a new order. */
  onReorder: (order: string[]) => void;
  /** These cards are about to leave the hand (played, put on the bottom, discarded). */
  onCardsLeaving: (keys: string[]) => void;
  cardCache: Record<string, CardDetail>;
  decisionRequest: DecisionRequest | null;
  canAct: boolean;
  /** Plays a land. `cardKey` names the clicked card, so it can glide to the battlefield. */
  onPlayLand: (groupId: GroupId, cardKey: string | null) => void;
  /** Casts a spell from hand. */
  onCastSpell?: ((groupId: GroupId) => void) | undefined;
  /** Takes a special action of a card in hand, such as discarding it (rule 116.2e). */
  onSpecialAction?: ((groupId: GroupId, action: SpecialActionKind) => void) | undefined;
  /** Exiles the opening hand and draws that many cards (rule 103.5b). */
  onMulliganExileAndDraw?: ((groupId: GroupId) => void) | undefined;
  /** Performs an opening-hand action on a card after mulligans (rule 103.6). */
  onOpeningHandAction?: ((groupId: GroupId) => void) | undefined;
  onConfirmBottom: (cardIds: GroupId[]) => void;
  onConfirmDiscard: (cardIds: GroupId[]) => void;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

export function HandArea({
  seat,
  onPickChange,
  seatName = 'Seat 1',
  turnOrder,
  hand,
  order,
  onReorder,
  onCardsLeaving,
  cardCache,
  decisionRequest,
  canAct,
  onPlayLand,
  onCastSpell,
  onSpecialAction,
  onMulliganExileAndDraw,
  onOpeningHandAction,
  onConfirmBottom,
  onConfirmDiscard,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: HandAreaProps) {
  // The cards picked for the bottom or the discard, one key per card.
  const [pickedKeys, setPickedKeys] = useState<string[]>([]);
  // The clicked card that can also take a special action, while the player chooses.
  const [menuCard, setMenuCard] = useState<{ key: string | null; group: GroupView | Group } | null>(
    null,
  );
  // A card played or cast from the hand folds it, so the card is seen landing on the board.
  // The hand opens again when the pointer moves over it once the card is down, or comes back.
  const [resting, setResting] = useState(false);
  // Why the last clicked card cannot be played or cast, shown over the hand for a moment.
  const [note, setNote] = useState<string | null>(null);
  const noteTimer = useRef<number | null>(null);
  const showNote = (text: string) => {
    setNote(text);
    if (noteTimer.current !== null) window.clearTimeout(noteTimer.current);
    noteTimer.current = window.setTimeout(() => {
      noteTimer.current = null;
      setNote(null);
    }, NOTE_MS);
  };
  useEffect(
    () => () => {
      if (noteTimer.current !== null) window.clearTimeout(noteTimer.current);
    },
    [],
  );
  // The card under the pointer. A card that leaves the hand gets no mouseleave, so its zoom
  // is taken away here.
  const hoveredCard = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (hoveredCard.current && !hoveredCard.current.isConnected) {
      hoveredCard.current = null;
      onLeaveCard?.();
    }
  });
  const restSince = useRef(0);
  const rest = (at: number) => {
    restSince.current = at;
    setResting(true);
  };

  const isMulligan = canAct && decisionRequest?.kind === 'mulligan';
  const isLondon = canAct && decisionRequest?.kind === 'londonMulliganBottom';
  const isOpeningHand = canAct && decisionRequest?.kind === 'openingHandActions';
  const isDiscard = canAct && decisionRequest?.kind === 'discardToHandSize';
  const isPriority = canAct && decisionRequest?.kind === 'priority';
  const openingActionIds = isOpeningHand
    ? decisionRequest.cards
    : isMulligan
      ? (decisionRequest.exileAndDrawCards ?? [])
      : [];
  // A click on a card the engine does not let the seat play or cast says why instead.
  const explainsBlocks = !isMulligan && !isLondon && !isDiscard && !isOpeningHand;
  const blockedReasons = new Map(
    decisionRequest?.kind === 'priority' && canAct
      ? decisionRequest.blocked.map((b) => [b.groupId, b.reason] as const)
      : [],
  );
  const castableSpellIds = isPriority
    ? decisionRequest.actions.filter((a) => a.kind === 'castSpell').map((a) => a.groupId)
    : [];

  const neededPickCount = isLondon ? decisionRequest.count : isDiscard ? decisionRequest.count : 0;
  const totalSelectedCount = pickedKeys.length;

  const togglePick = (key: string) => {
    if (pickedKeys.includes(key)) {
      setPickedKeys(pickedKeys.filter((k) => k !== key));
    } else if (pickedKeys.length < neededPickCount) {
      setPickedKeys([...pickedKeys, key]);
    }
  };

  const handleConfirmPicks = () => {
    const ids: GroupId[] = pickedKeys.map(groupIdOfKey);
    onCardsLeaving(pickedKeys);
    if (isLondon) {
      onConfirmBottom(ids);
    } else if (isDiscard) {
      onConfirmDiscard(ids);
    }
    setPickedKeys([]);
  };

  // The pass control shows Confirm for a choice of cards. It confirms through a ref, so a new
  // pick does not hand it a new callback each time.
  const confirmRef = useRef(handleConfirmPicks);
  useLayoutEffect(() => {
    confirmRef.current = handleConfirmPicks;
  });
  const picking = isLondon || isDiscard;
  const ready = picking && totalSelectedCount === neededPickCount;
  useEffect(() => {
    onPickChange?.(
      picking
        ? {
            ready,
            confirm: () => {
              confirmRef.current();
            },
          }
        : null,
    );
  }, [picking, ready, onPickChange]);
  useEffect(
    () => () => {
      onPickChange?.(null);
    },
    [onPickChange],
  );

  const { shown, draggingKey, cardProps } = useHandDrag(order, onReorder, () => {
    onLeaveCard?.();
  });

  const legalLands = isPriority ? playableLandIds(decisionRequest) : [];

  const handSpecials = isPriority ? specialActions(decisionRequest) : [];

  const groupsById = new Map((hand ?? []).map((group) => [group.id, group]));

  /**
   * One card of the hand. `key` is null only for a hand too big to show card by card:
   * then the tile stands for its whole group and shows the count.
   */
  const renderCard = (
    key: string | null,
    group: GroupView | Group,
    index: number,
    total: number,
  ) => {
    const info = getGroupCardInfo(group, cardCache);
    const isPlayableLand = legalLands.includes(group.id);
    const isCastableSpell = castableSpellIds.includes(group.id);
    const hasSpecial = handSpecials.some((a) => a.groupId === group.id);
    const isOpeningAction = openingActionIds.includes(group.id);
    const isPickable =
      key !== null && (isLondon || isDiscard) && decisionRequest.cards.includes(group.id);
    const isPicked = key !== null && pickedKeys.includes(key);

    const zoomSrcs = zoomUrls(info);
    const displayUrl = zoomSrcs[0] ?? null;
    const gridUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'grid') : null;

    const handleMouseEnter = (e: MouseEvent<HTMLDivElement>) => {
      if (zoomSrcs.length > 0 && onHoverCard && !draggingKey) {
        hoveredCard.current = e.currentTarget;
        onHoverCard(zoomSrcs, e.currentTarget.getBoundingClientRect());
      }
    };

    const handleContextMenu = (e: MouseEvent<HTMLDivElement>) => {
      e.preventDefault();
      if (zoomSrcs.length > 0 && onContextMenuCard) {
        onContextMenuCard(zoomSrcs, e.currentTarget.getBoundingClientRect());
      }
    };

    const triggerCardAction = (timeStamp: number) => {
      if (hasSpecial) {
        onLeaveCard?.();
        setMenuCard({ key, group });
      } else if (isPlayableLand && isCastableSpell && onCastSpell) {
        if (key !== null) {
          onCardsLeaving([key]);
        }
        onCastSpell(group.id);
        rest(timeStamp);
      } else if (isPlayableLand) {
        if (key !== null) {
          onCardsLeaving([key]);
        }
        onPlayLand(group.id, key);
        rest(timeStamp);
      } else if (isCastableSpell && onCastSpell) {
        if (key !== null) {
          onCardsLeaving([key]);
        }
        onCastSpell(group.id);
        rest(timeStamp);
      } else if (isOpeningAction) {
        if (key !== null) {
          onCardsLeaving([key]);
        }
        if (isMulligan) {
          onMulliganExileAndDraw?.(group.id);
        } else {
          onOpeningHandAction?.(group.id);
        }
        rest(timeStamp);
      } else if (isPickable) {
        togglePick(key);
      } else if (explainsBlocks) {
        showNote(
          isPriority ? castBlockText(blockedReasons.get(group.id) ?? null) : NO_PRIORITY_TEXT,
        );
      }
    };

    const handleCardClick = (e: MouseEvent<HTMLDivElement>) => {
      triggerCardAction(e.timeStamp);
    };

    const dragProps = key !== null ? cardProps(key) : null;

    const handleCardKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
      dragProps?.onKeyDown(e);
      if (e.defaultPrevented) return;
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        triggerCardAction(e.timeStamp);
      }
    };

    const cardClasses = [
      'hand-card',
      isPlayableLand ? 'playable' : '',
      isCastableSpell || hasSpecial ? 'castable' : '',
      isOpeningAction ? 'opening-action' : '',
      isPicked ? 'selected-pick' : '',
      isPickable ? 'pickable' : '',
      key !== null && key === draggingKey ? 'dragging' : '',
    ]
      .filter(Boolean)
      .join(' ');

    const label =
      key === null
        ? `${formatQty(group.qty)} ${info.name}`
        : `${info.name}, card ${(index + 1).toString()} of ${total.toString()}`;

    const actionLabel = hasSpecial
      ? ' (click to choose an action)'
      : isPlayableLand && isCastableSpell
        ? ' (click to play or cast)'
        : isPlayableLand
          ? ' (click to play land)'
          : isCastableSpell
            ? ' (click to cast spell)'
            : isOpeningAction
              ? isMulligan
                ? ' (click to exile hand and draw)'
                : ' (click for opening-hand action)'
              : '';

    return (
      <div
        key={key ?? `group-${group.id.toString()}`}
        {...(dragProps ?? {})}
        className={cardClasses}
        data-group-id={group.id.toString()}
        data-card-key={key ?? undefined}
        data-kind={kindKey(group.state.kind)}
        data-zoom={displayUrl ?? undefined}
        onMouseEnter={handleMouseEnter}
        onMouseLeave={() => {
          hoveredCard.current = null;
          onLeaveCard?.();
        }}
        onContextMenu={handleContextMenu}
        onClick={handleCardClick}
        onKeyDown={handleCardKeyDown}
        role={
          isPlayableLand || isCastableSpell || isOpeningAction || isPickable || explainsBlocks
            ? 'button'
            : 'listitem'
        }
        tabIndex={
          key !== null || isPlayableLand || isCastableSpell || isOpeningAction ? 0 : undefined
        }
        aria-label={`${label}${actionLabel}${isPicked ? ' (selected)' : ''}`}
      >
        {/* The face lifts on hover. The card itself never moves, so its hit area stays put. */}
        <div className="hand-card-face">
          {gridUrl ? (
            <img src={gridUrl} alt={info.name} className="hand-img" draggable={false} />
          ) : (
            <div className="hand-card-fallback">{info.name}</div>
          )}
          {key === null && <span className="count">x{formatQty(group.qty)}</span>}
          {isPicked && <span className="pick-badge">✓</span>}
        </div>
      </div>
    );
  };

  // What the clicked card can do, read from the request so a stale choice cannot be sent.
  const menuId = menuCard?.group.id;
  const menuInfo = menuCard ? getGroupCardInfo(menuCard.group, cardCache) : null;
  const menuPicture = menuInfo?.printingId ? cardImageUrl(menuInfo.printingId, 0, 'grid') : null;
  const menuSpecial = handSpecials.find((a) => a.groupId === menuId);
  const menuActions: HandCardAction[] =
    menuId === undefined || !menuSpecial
      ? []
      : [
          'discard',
          ...(castableSpellIds.includes(menuId) ? (['cast'] as const) : []),
          ...(legalLands.includes(menuId) && !castableSpellIds.includes(menuId)
            ? (['play'] as const)
            : []),
        ];
  const handleMenuChoice = (action: HandCardAction, timeStamp: number) => {
    if (!menuCard || !menuSpecial) return;
    const { key, group } = menuCard;
    setMenuCard(null);
    if (key !== null) onCardsLeaving([key]);
    if (action === 'discard') onSpecialAction?.(group.id, menuSpecial.action);
    else if (action === 'cast') onCastSpell?.(group.id);
    else onPlayLand(group.id, key);
    rest(timeStamp);
  };

  return (
    <div
      className="hand-wrapper"
      data-seat={seat}
      data-resting={resting ? '' : undefined}
      onPointerLeave={() => {
        setResting(false);
      }}
      onPointerMove={(e) => {
        if (resting && e.timeStamp - restSince.current > HAND_REST_MS) setResting(false);
      }}
    >
      {/* Action controls next to hand if mulligan/bottom/opening-hand/discard */}
      {(isMulligan || isLondon || isOpeningHand || isDiscard) && (
        <div className="hand-controls" aria-label="Decision controls">
          {isMulligan && (
            <div className="mulligan-controls">
              <span className="mulligan-info">
                {seatName}: Keep opening hand?
                {turnOrder !== undefined && <span className="turn-order"> ({turnOrder})</span>}
                {decisionRequest.mulliganCount > 0
                  ? ` (Mulligan: ${decisionRequest.mulliganCount.toString()})`
                  : ''}
                {openingActionIds.length > 0 ? ' - or click a highlighted card to swap hand' : ''}
              </span>
            </div>
          )}

          {isOpeningHand && (
            <div className="opening-hand-controls">
              <span className="pick-info">
                {seatName}: Click a highlighted opening-hand card to use it, or click Done
              </span>
            </div>
          )}

          {isLondon && (
            <div className="bottom-controls">
              <span className="pick-info">
                Put {decisionRequest.count.toString()} card
                {decisionRequest.count > 1 ? 's' : ''} on bottom ({totalSelectedCount.toString()}/
                {decisionRequest.count.toString()})
              </span>
            </div>
          )}

          {isDiscard && (
            <div className="discard-controls">
              <span className="pick-info">
                Discard {decisionRequest.count.toString()} card
                {decisionRequest.count > 1 ? 's' : ''} ({totalSelectedCount.toString()}/
                {decisionRequest.count.toString()})
              </span>
            </div>
          )}
        </div>
      )}

      {/* Why a clicked card cannot be played or cast. The region is always there, so a screen
          reader announces the text when it appears. */}
      <div className="hand-note" role="status">
        {note}
      </div>

      {menuCard !== null && menuActions.length > 0 && (
        <HandCardDialog
          cardName={menuInfo?.name ?? 'Card'}
          imageUrl={menuPicture}
          actions={menuActions}
          onChoose={handleMenuChoice}
          onClose={() => {
            setMenuCard(null);
          }}
        />
      )}

      {/* Hand Cards */}
      <div className="hand" role="list" aria-label="Your hand">
        {!hand || hand.length === 0 ? (
          <div className="empty-hand">Empty hand</div>
        ) : shown ? (
          shown.map((key, index) => {
            const group = groupsById.get(groupIdOfKey(key));
            return group ? renderCard(key, group, index, shown.length) : null;
          })
        ) : (
          hand.map((group) => renderCard(null, group, 0, hand.length))
        )}
      </div>
    </div>
  );
}
