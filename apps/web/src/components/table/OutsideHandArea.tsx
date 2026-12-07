import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { CommanderView } from '../../generated/CommanderView';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import { formatQty } from '../cardStackUtils';
import { castBlockText, NO_PRIORITY_TEXT } from './castBlock';
import { getGroupCardInfo, zoomUrls } from './types';
import { kindKey } from './zoneAnimation';
import { ZONE_NAME, type OutsideCard } from './outsideHand';

/** How long the reason a card cannot be cast stays over the second hand. */
const NOTE_MS = 3500;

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
  /** The commanders of the game, for the tax of each one in the command zone. */
  commanders?: readonly CommanderView[] | undefined;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

/**
 * The second hand: every card outside the hand that the seat has a way to cast, such as a card
 * with flashback in the graveyard or an Adventure card on an adventure in exile. It sits next to
 * the hand and plays like it: a click casts the card, or says why it cannot be cast now.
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
  commanders = [],
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: OutsideHandAreaProps) {
  const [note, setNote] = useState<string | null>(null);
  const noteTimer = useRef<number | null>(null);
  const [resting, setResting] = useState(false);
  const restSince = useRef(0);
  useEffect(
    () => () => {
      if (noteTimer.current !== null) window.clearTimeout(noteTimer.current);
    },
    [],
  );
  if (cards.length === 0) return null;

  const showNote = (text: string) => {
    setNote(text);
    if (noteTimer.current !== null) window.clearTimeout(noteTimer.current);
    noteTimer.current = window.setTimeout(() => {
      noteTimer.current = null;
      setNote(null);
    }, NOTE_MS);
  };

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

  const renderCard = ({ group, zone }: OutsideCard) => {
    const info = getGroupCardInfo(group, cardCache);
    const canCast = castable.has(group.id);
    const canPlay = playable.has(group.id);
    const canTake = takeable.has(group.id);
    const abilityIndexes = activations.get(group.id) ?? [];
    const commander =
      zone === 'command'
        ? commanders.find((c) => c.commander === group.state.commander)
        : undefined;
    const tax = commander ? Number(commander.tax) : 0;
    const zoomSrcs = zoomUrls(info);
    const gridUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'grid') : null;

    const act = (timeStamp: number) => {
      if (canCast) {
        onCastSpell(group.id);
      } else if (canPlay) {
        onPlayLand(group.id, null);
      } else if (canTake) {
        onTakeCompanion?.(group.id);
      } else {
        showNote(priority ? castBlockText(blocked.get(group.id) ?? null) : NO_PRIORITY_TEXT);
        return;
      }
      restSince.current = timeStamp;
      setResting(true);
    };

    const action = canCast
      ? ' (click to cast spell)'
      : canPlay
        ? ' (click to play land)'
        : canTake
          ? ' (click to pay 3 and put it into your hand)'
          : '';
    const taxText = tax > 0 ? `, costs ${tax.toString()} more with commander tax` : '';
    const qty = formatQty(group.qty);
    return (
      <div
        key={group.id.toString()}
        className={[
          'hand-card',
          canCast || canTake || abilityIndexes.length > 0 ? 'castable' : '',
          canPlay ? 'playable' : '',
        ]
          .filter(Boolean)
          .join(' ')}
        data-group-id={group.id.toString()}
        data-kind={kindKey(group.state.kind)}
        data-zone={zone}
        role="button"
        tabIndex={0}
        aria-label={`${qty === '1' ? '' : `${qty} `}${info.name}, in ${ZONE_NAME[zone]}${taxText}${action}`}
        onMouseEnter={(e: MouseEvent<HTMLDivElement>) => {
          if (zoomSrcs.length > 0) onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
        }}
        onMouseLeave={onLeaveCard}
        onContextMenu={(e: MouseEvent<HTMLDivElement>) => {
          e.preventDefault();
          if (zoomSrcs.length > 0) {
            onContextMenuCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
          }
        }}
        onClick={(e) => {
          act(e.timeStamp);
        }}
        onKeyDown={(e: KeyboardEvent<HTMLDivElement>) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            act(e.timeStamp);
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
          {abilityIndexes.map((index) => (
            <button
              key={index}
              type="button"
              className="outside-activate"
              data-sound="confirm"
              aria-label={`Activate ability of ${info.name}`}
              onClick={(e) => {
                e.stopPropagation();
                onActivateAbility?.(group.id, index);
                restSince.current = e.timeStamp;
                setResting(true);
              }}
            >
              Activate
            </button>
          ))}
          {tax > 0 && (
            <span className="tax-badge" title={`Commander tax: ${tax.toString()} more mana`}>
              +{tax}
            </span>
          )}
        </div>
      </div>
    );
  };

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
      <div className="hand-note" role="status">
        {note}
      </div>
      <div className="hand" role="list" aria-label="Cards you can cast from other zones">
        {cards.map(renderCard)}
      </div>
    </div>
  );
}
