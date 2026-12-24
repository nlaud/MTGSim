import { useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { AbilityText } from '../../generated/AbilityText';
import type { CardDetail } from '../../generated/CardDetail';
import type { CommanderView } from '../../generated/CommanderView';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import { formatQty } from '../cardStackUtils';
import { activatedAbilityWords, plotAction, type CardAction } from './cardActions';
import { castBlockText, NO_PRIORITY_TEXT } from './castBlock';
import { OutsideCardActionDialog } from './OutsideCardActionDialog';
import { specialActions } from './priority';
import { getGroupCardInfo, zoomUrls } from './types';
import type { HandCardKey } from './handOrder';
import { useHandDrag } from './useHandDrag';
import { kindKey } from './zoneAnimation';
import { ZONE_NAME, type OutsideCard } from './outsideHand';

const REST_MS = 700;

interface OutsideHandAreaProps {
  seat: number;
  cards: OutsideCard[];
  cardCache: Record<string, CardDetail>;
  decisionRequest: DecisionRequest | null;
  canAct: boolean;
  onPlayLand: (groupId: GroupId, cardKey: HandCardKey | null) => void;
  onCastSpell: (groupId: GroupId) => void;
  onTakeCompanion?: ((groupId: GroupId) => void) | undefined;
  onSpecialAction?: ((groupId: GroupId, action: SpecialActionKind) => void) | undefined;
  onActivateAbility?: ((groupId: GroupId, abilityIndex: number) => void) | undefined;
  abilityTexts?: readonly AbilityText[] | undefined;
  commanders?: readonly CommanderView[] | undefined;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onNotice?: ((text: string) => void) | undefined;
}

export function OutsideHandArea({
  seat,
  cards,
  cardCache,
  decisionRequest,
  canAct,
  onPlayLand,
  onCastSpell,
  onTakeCompanion,
  onSpecialAction,
  onActivateAbility,
  abilityTexts = [],
  commanders = [],
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
  onNotice,
}: OutsideHandAreaProps) {
  const [resting, setResting] = useState(false);
  const restSince = useRef(0);
  const [menuId, setMenuId] = useState<GroupId | null>(null);

  const priority = canAct && decisionRequest?.kind === 'priority' ? decisionRequest : null;
  const castable = new Set(
    priority?.actions.flatMap((a) => (a.kind === 'castSpell' ? [a.groupId] : [])) ?? [],
  );
  const takeable = new Set(
    priority?.actions.flatMap((a) => (a.kind === 'takeCompanion' ? [a.groupId] : [])) ?? [],
  );
  const playable = new Set(
    priority?.actions.flatMap((a) => (a.kind === 'playLand' ? [a.groupId] : [])) ?? [],
  );
  const activations = new Map<GroupId, number[]>();
  for (const a of priority?.actions ?? []) {
    if (a.kind === 'activateAbility') {
      activations.set(a.groupId, [...(activations.get(a.groupId) ?? []), a.abilityIndex]);
    }
  }
  const blocked = new Map(priority?.blocked.map((b) => [b.groupId, b.reason] as const) ?? []);

  const manaCostOf = (group: OutsideCard['group']) =>
    group.state.kind?.kind === 'card' ? cardCache[group.state.kind.value]?.manaCost : undefined;

  const actionsOf = ({ group }: OutsideCard): CardAction[] => {
    const { name } = getGroupCardInfo(group, cardCache);
    const legal = { costText: '', isLegal: true, disabledReason: null };
    const actions: CardAction[] = [];
    if (castable.has(group.id)) {
      actions.push({
        ...legal,
        key: 'cast',
        run: { kind: 'cast' },
        kindLabel: 'Cast',
        effectText: `Cast ${name}.`,
      });
    }
    if (playable.has(group.id)) {
      actions.push({
        ...legal,
        key: 'play',
        run: { kind: 'play' },
        kindLabel: 'Play',
        effectText: `Play ${name}.`,
      });
    }
    if (takeable.has(group.id)) {
      actions.push({
        ...legal,
        key: 'companion',
        run: { kind: 'companion' },
        kindLabel: 'Special',
        costText: '{3}',
        effectText: `Put ${name} into your hand.`,
      });
    }
    for (const special of priority ? specialActions(priority) : []) {
      if (special.groupId === group.id && special.action.kind === 'plot') {
        actions.push(plotAction(group.id, special.action, name, abilityTexts, manaCostOf(group)));
      }
    }
    for (const abilityIndex of activations.get(group.id) ?? []) {
      const words = activatedAbilityWords(group.id, abilityIndex, null, name, abilityTexts);
      actions.push({
        ...legal,
        key: `ability-${abilityIndex.toString()}`,
        run: { kind: 'ability', abilityIndex },
        kindLabel: 'Activated',
        costText: words.cost,
        effectText: words.effect,
      });
    }
    return actions;
  };

  const run = (groupId: GroupId, action: CardAction, timeStamp: number) => {
    setMenuId(null);
    onLeaveCard?.();
    switch (action.run.kind) {
      case 'cast':
        onCastSpell(groupId);
        break;
      case 'play':
        onPlayLand(groupId, null);
        break;
      case 'companion':
        onTakeCompanion?.(groupId);
        break;
      case 'ability':
        onActivateAbility?.(groupId, action.run.abilityIndex);
        break;
      case 'special':
        onSpecialAction?.(groupId, action.run.action);
        break;
      case 'convoke':
        return;
    }
    restSince.current = timeStamp;
    setResting(true);
  };

  const act = (card: OutsideCard, timeStamp: number) => {
    const actions = actionsOf(card);
    const only = actions.length === 1 ? actions[0] : undefined;
    if (only) {
      run(card.group.id, only, timeStamp);
    } else if (actions.length > 1) {
      onLeaveCard?.();
      setMenuId(card.group.id);
    } else if (card.suspended) {
      onNotice?.('Its owner casts it when the last time counter is removed');
    } else {
      onNotice?.(priority ? castBlockText(blocked.get(card.group.id) ?? null) : NO_PRIORITY_TEXT);
    }
  };

  const { draggingKey, outKey, cardProps } = useHandDrag({
    order: cards.map((c) => c.group.id.toString()),
    onDragStart: () => {
      onLeaveCard?.();
    },
    onDropOut: (key, timeStamp) => {
      const card = cards.find((c) => c.group.id.toString() === key);
      if (card) act(card, timeStamp);
    },
  });

  if (cards.length === 0) return null;

  const renderCard = (card: OutsideCard) => {
    const { group, zone } = card;
    const info = getGroupCardInfo(group, cardCache);
    const actions = actionsOf(card);
    const canPlay = playable.has(group.id);
    const key = group.id.toString();
    const commander =
      zone === 'command'
        ? commanders.find((c) => c.commander === group.state.commander)
        : undefined;
    const tax = commander ? Number(commander.tax) : 0;
    const zoomSrcs = zoomUrls(info);
    const gridUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'grid') : null;

    const hints = {
      convoke: '',
      cast: ' (click to cast spell)',
      play: ' (click to play land)',
      companion: ' (click to pay 3 and put it into your hand)',
      ability: ' (click to activate its ability)',
      special: ' (click to plot it)',
    };
    const first = actions[0];
    const hint =
      actions.length > 1 ? ' (click to choose an action)' : first ? hints[first.run.kind] : '';
    const taxText = tax > 0 ? `, costs ${tax.toString()} more with commander tax` : '';
    const qty = formatQty(group.qty);
    const timeCounters = card.suspended ? formatQty(group.state.counters.time ?? '0') : null;
    const place =
      'foretold' in group.state && group.state.foretold
        ? 'Foretold'
        : 'plotted' in group.state && group.state.plotted
          ? 'Plotted'
          : 'warped' in group.state && group.state.warped
            ? 'Warped'
            : ZONE_NAME[zone];
    const placeText =
      place === 'Foretold' || place === 'Plotted' || place === 'Warped'
        ? `${place.toLowerCase()} in exile`
        : `in ${place}`;
    const timeText =
      timeCounters === null
        ? ''
        : `, suspended with ${timeCounters} time ${timeCounters === '1' ? 'counter' : 'counters'}`;
    return (
      <div
        key={key}
        {...cardProps(key)}
        className={[
          'hand-card',
          actions.some((a) => a.run.kind !== 'play') ? 'castable' : '',
          canPlay ? 'playable' : '',
          key === draggingKey ? 'dragging' : '',
          key === outKey ? 'dragged-out' : '',
        ]
          .filter(Boolean)
          .join(' ')}
        data-group-id={group.id.toString()}
        data-kind={kindKey(group.state.kind)}
        data-zone={zone}
        role="button"
        tabIndex={0}
        aria-label={`${qty === '1' ? '' : `${qty} `}${info.name}, ${placeText}${timeText}${taxText}${hint}`}
        onMouseEnter={(e: MouseEvent<HTMLDivElement>) => {
          if (zoomSrcs.length > 0 && !draggingKey) {
            onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
          }
        }}
        onMouseLeave={onLeaveCard}
        onContextMenu={(e: MouseEvent<HTMLDivElement>) => {
          e.preventDefault();
          if (zoomSrcs.length > 0) {
            onContextMenuCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
          }
        }}
        onClick={(e) => {
          act(card, e.timeStamp);
        }}
        onKeyDown={(e: KeyboardEvent<HTMLDivElement>) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            act(card, e.timeStamp);
          }
        }}
      >
        <div className="hand-card-face">
          {gridUrl ? (
            <img src={gridUrl} alt={info.name} className="hand-img" draggable={false} />
          ) : (
            <div className="hand-card-fallback">{info.name}</div>
          )}
          {qty !== '1' && <span className="count">x{qty}</span>}
          <span className="zone-tag">
            {timeCounters === null ? place : `Suspended: ${timeCounters}`}
          </span>
          {tax > 0 && (
            <span className="tax-badge" title={`Commander tax: ${tax.toString()} more mana`}>
              +{tax}
            </span>
          )}
        </div>
      </div>
    );
  };

  const menuCard = cards.find((c) => c.group.id === menuId);
  const menuActions = menuCard ? actionsOf(menuCard) : [];
  const menuInfo = menuCard ? getGroupCardInfo(menuCard.group, cardCache) : null;

  return (
    <div
      className="hand-wrapper outside-hand"
      data-seat={seat}
      data-resting={resting ? '' : undefined}
      onPointerLeave={() => {
        setResting(false);
      }}
      onPointerMove={(e) => {
        if (resting && e.timeStamp - restSince.current > REST_MS) setResting(false);
      }}
    >
      {menuCard && menuInfo && menuActions.length > 0 && (
        <OutsideCardActionDialog
          cardName={menuInfo.name}
          imageUrl={menuInfo.printingId ? cardImageUrl(menuInfo.printingId, 0, 'grid') : null}
          actions={menuActions}
          onChoose={(action, timeStamp) => {
            run(menuCard.group.id, action, timeStamp);
          }}
          onClose={() => {
            setMenuId(null);
          }}
        />
      )}
      <div className="hand" role="list" aria-label="Cards you can use from other zones">
        {cards.map(renderCard)}
      </div>
    </div>
  );
}
