import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { AbilityText } from '../../generated/AbilityText';
import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { HandCardsPurpose } from '../../generated/HandCardsPurpose';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import { formatQty } from '../cardStackUtils';
import {
  activatedAbilityWords,
  foretellAction,
  plotAction,
  suspendAction,
  type CardAction,
} from './cardActions';
import { castBlockText, NO_PRIORITY_TEXT } from './castBlock';
import { HandCardDialog, type HandCardAction } from './HandCardDialog';
import { OutsideCardActionDialog } from './OutsideCardActionDialog';
import {
  groupIdOfKey,
  groupPickKey,
  isHandCardKey,
  type GroupPickKey,
  type HandCardKey,
} from './handOrder';
import { playableLandIds, specialActions } from './priority';
import { useHandDrag } from './useHandDrag';
import { getGroupCardInfo, zoomUrls } from './types';
import { kindKey } from './zoneAnimation';

const HAND_REST_MS = 700;

const HAND_CARDS_PROMPTS: Record<HandCardsPurpose, string> = {
  amplify: 'Amplify: reveal any number of cards that share a creature type',
  splice: 'Splice: click cards in the order their text is added to the spell',
  discard: 'Click a card to discard for the cost',
  reveal: 'Click a card to reveal for the cost',
  exile: 'Click a card to exile for the cost',
  auraSwap: 'Aura swap: click an Aura card to exchange with the Aura on the battlefield',
  discardToLibrary: 'Click discarded cards to put them on top of your library, the last one on top',
};

const HAND_CARDS_VERBS: Record<HandCardsPurpose, string> = {
  amplify: 'Reveal',
  splice: 'Splice',
  discard: 'Discard',
  reveal: 'Reveal',
  exile: 'Exile',
  auraSwap: 'Swap',
  discardToLibrary: 'Put on library',
};

const HAND_CARDS_NONE: Record<HandCardsPurpose, string> = {
  amplify: 'Reveal none',
  splice: 'Splice none',
  discard: 'Discard none',
  reveal: 'Reveal none',
  exile: 'Exile none',
  auraSwap: 'Swap none',
  discardToLibrary: 'All to graveyard',
};

export interface HandPick {
  ready: boolean;
  label: string;
  confirm: () => void;
}

interface HandAreaProps {
  seat?: number | undefined;
  onPickChange?: ((pick: HandPick | null) => void) | undefined;
  seatName?: string;
  turnOrder?: string | undefined;
  hand: (GroupView | Group)[] | null;
  order: HandCardKey[] | null;
  onReorder: (order: HandCardKey[]) => void;
  onCardsLeaving: (keys: HandCardKey[]) => void;
  cardCache: Record<string, CardDetail>;
  decisionRequest: DecisionRequest | null;
  canAct: boolean;
  onPlayLand: (groupId: GroupId, cardKey: HandCardKey | null) => void;
  onCastSpell?: ((groupId: GroupId) => void) | undefined;
  onSpecialAction?: ((groupId: GroupId, action: SpecialActionKind) => void) | undefined;
  onActivateAbility?: ((groupId: GroupId, abilityIndex: number) => void) | undefined;
  abilityTexts?: readonly AbilityText[] | undefined;
  onMulliganExileAndDraw?: ((groupId: GroupId) => void) | undefined;
  onOpeningHandAction?: ((groupId: GroupId) => void) | undefined;
  onConfirmBottom: (cardIds: GroupId[]) => void;
  onConfirmDiscard: (cardIds: GroupId[]) => void;
  onConfirmHandCards?: ((cardIds: GroupId[]) => void) | undefined;
  onBehold?: ((groupId: GroupId) => void) | undefined;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onNotice?: ((text: string) => void) | undefined;
}

function selectedLabel(key: string | null, pickCount: number): string {
  if (pickCount === 0) return '';
  return key === null ? ` (${pickCount.toString()} selected)` : ' (selected)';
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
  onActivateAbility,
  abilityTexts = [],
  onMulliganExileAndDraw,
  onOpeningHandAction,
  onConfirmBottom,
  onConfirmDiscard,
  onConfirmHandCards,
  onBehold,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
  onNotice,
}: HandAreaProps) {
  const [pickedKeys, setPickedKeys] = useState<(HandCardKey | GroupPickKey)[]>([]);
  const [menuCard, setMenuCard] = useState<{
    key: HandCardKey | null;
    group: GroupView | Group;
  } | null>(null);
  const [resting, setResting] = useState(false);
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
  const isHandCards = canAct && decisionRequest?.kind === 'chooseHandCards';
  const isPriority = canAct && decisionRequest?.kind === 'priority';
  const beholdIds =
    canAct && decisionRequest?.kind === 'chooseBehold' ? decisionRequest.options : [];
  const openingActionIds = isOpeningHand
    ? decisionRequest.cards
    : isMulligan
      ? (decisionRequest.exileAndDrawCards ?? [])
      : [];
  const explainsBlocks =
    !isMulligan &&
    !isLondon &&
    !isDiscard &&
    !isHandCards &&
    !isOpeningHand &&
    beholdIds.length === 0;
  const blockedReasons = new Map(
    decisionRequest?.kind === 'priority' && canAct
      ? decisionRequest.blocked.map((b) => [b.groupId, b.reason] as const)
      : [],
  );
  const castableSpellIds = isPriority
    ? decisionRequest.actions.filter((a) => a.kind === 'castSpell').map((a) => a.groupId)
    : [];

  const minPickCount =
    isLondon || isDiscard ? decisionRequest.count : isHandCards ? decisionRequest.min : 0;
  const maxPickCount = isHandCards ? (decisionRequest.max ?? Infinity) : minPickCount;
  const totalSelectedCount = pickedKeys.length;

  const togglePick = (key: HandCardKey) => {
    if (pickedKeys.includes(key)) {
      setPickedKeys(pickedKeys.filter((k) => k !== key));
    } else if (pickedKeys.length < maxPickCount) {
      setPickedKeys([...pickedKeys, key]);
    }
  };

  const pickedFrom = (group: GroupView | Group) =>
    pickedKeys.filter((k) => groupIdOfKey(k) === group.id);

  const pickFromGroup = (group: GroupView | Group) => {
    const picked = pickedFrom(group);
    if (picked.length < Number(group.qty) && pickedKeys.length < maxPickCount) {
      setPickedKeys([...pickedKeys, groupPickKey(group.id, picked.length)]);
    } else {
      setPickedKeys(pickedKeys.filter((k) => !picked.includes(k)));
    }
  };

  const handleConfirmPicks = () => {
    const ids: GroupId[] = pickedKeys.map(groupIdOfKey);
    if (isHandCards) {
      onConfirmHandCards?.(ids);
      setPickedKeys([]);
      return;
    }
    onCardsLeaving(pickedKeys.filter(isHandCardKey));
    if (isLondon) {
      onConfirmBottom(ids);
    } else if (isDiscard) {
      onConfirmDiscard(ids);
    }
    setPickedKeys([]);
  };

  const confirmRef = useRef(handleConfirmPicks);
  useLayoutEffect(() => {
    confirmRef.current = handleConfirmPicks;
  });
  const picking = isLondon || isDiscard || isHandCards;
  const pickLabel = !isHandCards
    ? 'Confirm'
    : totalSelectedCount === 0
      ? decisionRequest.min > 0
        ? HAND_CARDS_VERBS[decisionRequest.purpose]
        : HAND_CARDS_NONE[decisionRequest.purpose]
      : `${HAND_CARDS_VERBS[decisionRequest.purpose]} ${totalSelectedCount.toString()}`;
  const ready = picking && totalSelectedCount >= minPickCount && totalSelectedCount <= maxPickCount;
  useEffect(() => {
    onPickChange?.(
      picking
        ? {
            ready,
            label: pickLabel,
            confirm: () => {
              confirmRef.current();
            },
          }
        : null,
    );
  }, [picking, ready, pickLabel, onPickChange]);
  useEffect(
    () => () => {
      onPickChange?.(null);
    },
    [onPickChange],
  );

  const legalLands = isPriority ? playableLandIds(decisionRequest) : [];

  const handSpecials = isPriority ? specialActions(decisionRequest) : [];

  const groupsById = new Map((hand ?? []).map((group) => [group.id, group]));
  const handActivations = new Map<GroupId, number[]>();
  if (isPriority) {
    for (const action of decisionRequest.actions) {
      if (action.kind === 'activateAbility' && groupsById.has(action.groupId)) {
        handActivations.set(action.groupId, [
          ...(handActivations.get(action.groupId) ?? []),
          action.abilityIndex,
        ]);
      }
    }
  }

  const optionsOf = (group: GroupView | Group) => ({
    isPlayableLand: legalLands.includes(group.id),
    isCastableSpell: castableSpellIds.includes(group.id),
    hasSpecial: handSpecials.some((a) => a.groupId === group.id),
    hasAbility: (handActivations.get(group.id)?.length ?? 0) > 0,
    isOpeningAction: openingActionIds.includes(group.id),
    isPickable:
      ((isLondon || isDiscard) && decisionRequest.cards.includes(group.id)) ||
      (isHandCards && decisionRequest.options.includes(group.id)) ||
      beholdIds.includes(group.id),
  });

  const triggerCardAction = (
    key: HandCardKey | null,
    group: GroupView | Group,
    timeStamp: number,
  ) => {
    const { isPlayableLand, isCastableSpell, hasSpecial, hasAbility, isOpeningAction, isPickable } =
      optionsOf(group);
    if (hasSpecial || hasAbility) {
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
    } else if (isPickable && beholdIds.includes(group.id)) {
      onBehold?.(group.id);
    } else if (isPickable) {
      if (key !== null) togglePick(key);
      else pickFromGroup(group);
    } else if (explainsBlocks) {
      onNotice?.(
        isPriority ? castBlockText(blockedReasons.get(group.id) ?? null) : NO_PRIORITY_TEXT,
      );
    }
  };

  const { shown, draggingKey, outKey, cardProps } = useHandDrag({
    order,
    onReorder,
    onDragStart: () => {
      onLeaveCard?.();
    },
    onDropOut: (key, timeStamp) => {
      const group = groupsById.get(groupIdOfKey(key));
      if (group) triggerCardAction(key, group, timeStamp);
    },
  });

  const renderCard = (
    key: HandCardKey | null,
    group: GroupView | Group,
    index: number,
    total: number,
  ) => {
    const info = getGroupCardInfo(group, cardCache);
    const { isPlayableLand, isCastableSpell, hasSpecial, hasAbility, isOpeningAction, isPickable } =
      optionsOf(group);
    const canSuspend = handSpecials.some(
      (a) => a.groupId === group.id && a.action.kind === 'suspend',
    );
    const canForetell = handSpecials.some(
      (a) => a.groupId === group.id && a.action.kind === 'foretell',
    );
    const canPlot = handSpecials.some((a) => a.groupId === group.id && a.action.kind === 'plot');
    const pickCount = key !== null ? (pickedKeys.includes(key) ? 1 : 0) : pickedFrom(group).length;
    const isPicked = pickCount > 0;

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

    const handleCardClick = (e: MouseEvent<HTMLDivElement>) => {
      triggerCardAction(key, group, e.timeStamp);
    };

    const dragProps = key !== null ? cardProps(key) : null;

    const handleCardKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
      dragProps?.onKeyDown(e);
      if (e.defaultPrevented) return;
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        triggerCardAction(key, group, e.timeStamp);
      }
    };

    const cardClasses = [
      'hand-card',
      isPlayableLand ? 'playable' : '',
      isCastableSpell || hasSpecial ? 'castable' : '',
      hasAbility ? 'activatable' : '',
      isOpeningAction ? 'opening-action' : '',
      isPicked ? 'selected-pick' : '',
      isPickable ? 'pickable' : '',
      beholdIds.includes(group.id) || (isHandCards && isPickable) ? 'target-legal' : '',
      key !== null && key === draggingKey ? 'dragging' : '',
      key !== null && key === outKey ? 'dragged-out' : '',
    ]
      .filter(Boolean)
      .join(' ');

    const label =
      key === null
        ? `${formatQty(group.qty)} ${info.name}`
        : `${info.name}, card ${(index + 1).toString()} of ${total.toString()}`;

    const actionLabel = hasSpecial
      ? ' (click to choose an action)'
      : hasAbility
        ? isPlayableLand || isCastableSpell
          ? ' (click to choose an action)'
          : ' (click to activate ability)'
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
          isPlayableLand ||
          isCastableSpell ||
          hasSpecial ||
          hasAbility ||
          isOpeningAction ||
          isPickable ||
          explainsBlocks
            ? 'button'
            : 'listitem'
        }
        tabIndex={
          key !== null ||
          isPlayableLand ||
          isCastableSpell ||
          hasSpecial ||
          hasAbility ||
          isOpeningAction ||
          isPickable
            ? 0
            : undefined
        }
        aria-label={`${label}${actionLabel}${selectedLabel(key, pickCount)}`}
      >
        <div className="hand-card-face">
          {gridUrl ? (
            <img src={gridUrl} alt={info.name} className="hand-img" draggable={false} />
          ) : (
            <div className="hand-card-fallback">{info.name}</div>
          )}
          {key === null && <span className="count">x{formatQty(group.qty)}</span>}
          {(hasAbility || canSuspend || canForetell || canPlot) && (
            <span className="hand-ability-badge" aria-hidden="true">
              {hasAbility ? 'Ability' : canSuspend ? 'Suspend' : canForetell ? 'Foretell' : 'Plot'}
            </span>
          )}
          {isPicked && (
            <span className="pick-badge">{key === null ? `✓${pickCount.toString()}` : '✓'}</span>
          )}
        </div>
      </div>
    );
  };

  const menuId = menuCard?.group.id;
  const menuInfo = menuCard ? getGroupCardInfo(menuCard.group, cardCache) : null;
  const menuPicture = menuInfo?.printingId ? cardImageUrl(menuInfo.printingId, 0, 'grid') : null;
  const menuSpecials = handSpecials.filter((a) => a.groupId === menuId);
  const menuSuspends = menuSpecials.flatMap(({ action }) =>
    action.kind === 'suspend' ? [action] : [],
  );
  const menuForetell = menuSpecials.find(({ action }) => action.kind === 'foretell');
  const menuPlots = menuSpecials.flatMap(({ action }) => (action.kind === 'plot' ? [action] : []));
  const menuSpecial = menuSpecials.find(
    ({ action }) =>
      action.kind !== 'suspend' && action.kind !== 'foretell' && action.kind !== 'plot',
  );
  const menuAbilityIndices = menuId === undefined ? [] : (handActivations.get(menuId) ?? []);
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
  const menuCardActions: CardAction[] = (() => {
    if (menuId === undefined) return [];
    if (
      menuAbilityIndices.length === 0 &&
      menuSuspends.length === 0 &&
      menuPlots.length === 0 &&
      !menuForetell
    ) {
      return [];
    }
    const name = menuInfo?.name ?? 'Card';
    const legal = { costText: '', isLegal: true, disabledReason: null };
    const list: CardAction[] = [];
    if (castableSpellIds.includes(menuId)) {
      list.push({
        ...legal,
        key: 'cast',
        run: { kind: 'cast' },
        kindLabel: 'Cast',
        effectText: `Cast ${name}.`,
      });
    }
    if (legalLands.includes(menuId)) {
      list.push({
        ...legal,
        key: 'play',
        run: { kind: 'play' },
        kindLabel: 'Play',
        effectText: `Play ${name}.`,
      });
    }
    if (menuSpecial) {
      list.push({
        ...legal,
        key: 'special',
        run: { kind: 'special', action: menuSpecial.action },
        kindLabel: 'Special',
        effectText: `Discard ${name}.`,
      });
    }
    list.push(...menuSuspends.map((action) => suspendAction(menuId, action, name, abilityTexts)));
    if (menuForetell) {
      list.push(foretellAction(menuId, menuForetell.action, name, abilityTexts));
    }
    list.push(...menuPlots.map((action) => plotAction(menuId, action, name, abilityTexts)));
    for (const abilityIndex of menuAbilityIndices) {
      const words = activatedAbilityWords(menuId, abilityIndex, null, name, abilityTexts);
      list.push({
        ...legal,
        key: `ability-${abilityIndex.toString()}`,
        run: { kind: 'ability', abilityIndex },
        kindLabel: 'Activated',
        costText: words.cost,
        effectText: words.effect,
      });
    }
    return list;
  })();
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
  const handleCardActionChoice = (action: CardAction, timeStamp: number) => {
    if (!menuCard) return;
    const { key, group } = menuCard;
    setMenuCard(null);
    if (key !== null) onCardsLeaving([key]);
    switch (action.run.kind) {
      case 'cast':
        onCastSpell?.(group.id);
        break;
      case 'play':
        onPlayLand(group.id, key);
        break;
      case 'special':
        onSpecialAction?.(group.id, action.run.action);
        break;
      case 'ability':
        onActivateAbility?.(group.id, action.run.abilityIndex);
        break;
      case 'companion':
      case 'convoke':
        return;
    }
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
      {(isMulligan || isLondon || isOpeningHand || isDiscard || isHandCards) && (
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

          {isHandCards && (
            <div className="discard-controls">
              <span className="pick-info">
                {decisionRequest.purpose === 'discard' && decisionRequest.min > 1
                  ? `Click ${decisionRequest.min.toString()} cards to discard for the cost`
                  : HAND_CARDS_PROMPTS[decisionRequest.purpose]}{' '}
                ({totalSelectedCount.toString()} chosen)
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

      {menuCard !== null && menuCardActions.length > 0 ? (
        <OutsideCardActionDialog
          cardName={menuInfo?.name ?? 'Card'}
          imageUrl={menuPicture}
          actions={menuCardActions}
          onChoose={handleCardActionChoice}
          onClose={() => {
            setMenuCard(null);
          }}
        />
      ) : (
        menuCard !== null &&
        menuActions.length > 0 && (
          <HandCardDialog
            cardName={menuInfo?.name ?? 'Card'}
            imageUrl={menuPicture}
            actions={menuActions}
            onChoose={handleMenuChoice}
            onClose={() => {
              setMenuCard(null);
            }}
          />
        )
      )}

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
