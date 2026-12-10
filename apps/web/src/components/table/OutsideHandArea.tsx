import { useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { AbilityText } from '../../generated/AbilityText';
import type { CardDetail } from '../../generated/CardDetail';
import type { CommanderView } from '../../generated/CommanderView';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import { formatQty } from '../cardStackUtils';
import { activatedAbilityWords, type CardAction } from './cardActions';
import { castBlockText, NO_PRIORITY_TEXT } from './castBlock';
import { OutsideCardActionDialog } from './OutsideCardActionDialog';
import { getGroupCardInfo, zoomUrls } from './types';
import { useHandDrag } from './useHandDrag';
import { kindKey } from './zoneAnimation';
import { ZONE_NAME, type OutsideCard } from './outsideHand';

/** How long the second hand stays folded after a card leaves it, while the card lands. */
const REST_MS = 700;

interface OutsideHandAreaProps {
  /** The seat whose cards these are. */
  seat: number;
  cards: OutsideCard[];
  cardCache: Record<string, CardDetail>;
  decisionRequest: DecisionRequest | null;
  canAct: boolean;
  onPlayLand: (groupId: GroupId, cardKey: string | null) => void;
  onCastSpell: (groupId: GroupId) => void;
  /** Takes the companion into the hand (rule 116.2g). */
  onTakeCompanion?: ((groupId: GroupId) => void) | undefined;
  /** Activates an ability of a card that works from the graveyard (rule 113.6j). */
  onActivateAbility?: ((groupId: GroupId, abilityIndex: number) => void) | undefined;
  /** The rules text of the abilities, from the view. */
  abilityTexts?: readonly AbilityText[] | undefined;
  /** The commanders of the game, for the tax of each one in the command zone. */
  commanders?: readonly CommanderView[] | undefined;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  /** Says why a clicked card cannot be used now, in the message line of the table. */
  onNotice?: ((text: string) => void) | undefined;
}

/**
 * The second hand: every card outside the hand that the seat has a way to cast, such as a card
 * with flashback in the graveyard or an Adventure card on an adventure in exile, and every card
 * in the graveyard with an ability to activate there. It sits next to the hand and plays like it:
 * a click on a card, or dragging it out, casts it or activates its ability, or says why that
 * cannot be done now. A card that can do more than one thing asks which.
 */
export function OutsideHandArea({
  seat,
  cards,
  cardCache,
  decisionRequest,
  canAct,
  onPlayLand,
  onCastSpell,
  onTakeCompanion,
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
  // The clicked card that can do more than one thing, while the player chooses.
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

  /** Everything the card can do now. */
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
        return;
    }
    restSince.current = timeStamp;
    setResting(true);
  };

  /** What a click on a card does, or letting go of it over the table. */
  const act = (card: OutsideCard, timeStamp: number) => {
    const actions = actionsOf(card);
    const only = actions.length === 1 ? actions[0] : undefined;
    if (only) {
      run(card.group.id, only, timeStamp);
    } else if (actions.length > 1) {
      onLeaveCard?.();
      setMenuId(card.group.id);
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
      cast: ' (click to cast spell)',
      play: ' (click to play land)',
      companion: ' (click to pay 3 and put it into your hand)',
      ability: ' (click to activate its ability)',
      special: '',
    };
    const first = actions[0];
    const hint =
      actions.length > 1 ? ' (click to choose an action)' : first ? hints[first.run.kind] : '';
    const taxText = tax > 0 ? `, costs ${tax.toString()} more with commander tax` : '';
    const qty = formatQty(group.qty);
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
        aria-label={`${qty === '1' ? '' : `${qty} `}${info.name}, in ${ZONE_NAME[zone]}${taxText}${hint}`}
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
          <span className="zone-tag">{ZONE_NAME[zone]}</span>
          {tax > 0 && (
            <span className="tax-badge" title={`Commander tax: ${tax.toString()} more mana`}>
              +{tax}
            </span>
          )}
        </div>
      </div>
    );
  };

  // What the clicked card can do, read from the request so a stale choice cannot be sent.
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
