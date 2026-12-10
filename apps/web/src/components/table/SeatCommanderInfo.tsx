import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { CommanderView } from '../../generated/CommanderView';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';
import { commanderSlots, damageChips, seatEmblems, taxOf } from './commanderStatus';
import { getGroupCardInfo, zoomUrls } from './types';
import type { CardZoomHandler } from './types';

export interface SeatCommanderDamageProps {
  seatIndex: number;
  seatName: string;
  playerNames: readonly string[];
  commanders: readonly CommanderView[];
  /** The combat damage from one commander that makes a player lose, when the format has it. */
  damageLimit: Qty | null;
  cardCache: Record<string, CardDetail>;
}

export function SeatCommanderDamage({
  seatIndex,
  seatName,
  playerNames,
  commanders,
  damageLimit,
  cardCache,
}: SeatCommanderDamageProps) {
  const chips = damageChips(commanders, seatIndex, damageLimit, cardCache);
  const seatLabel = (seat: number) => playerNames[seat] ?? `Seat ${(seat + 1).toString()}`;

  return (
    <div
      className="seat-commander-damage"
      aria-label={chips.length > 0 ? `${seatName}'s commander damage` : undefined}
    >
      {chips.map((chip) => {
        const from = seatLabel(chip.from);
        const limitText = damageLimit !== null ? `/${formatQty(damageLimit)}` : '';
        const named = chip.cardName ? ` (${chip.cardName})` : '';
        const sentence = `${formatQty(chip.damage)} combat damage from ${from}'s commander${named}`;
        return (
          <span
            key={chip.commander}
            className={`damage-chip ${chip.level}`}
            data-commander={chip.commander}
            title={chip.level === 'lethal' ? `${sentence}: lethal` : sentence}
            tabIndex={0}
            role="img"
            aria-label={chip.level === 'lethal' ? `${sentence}, lethal` : sentence}
          >
            <span className="damage-from">
              from {from}
              {named}
            </span>
            <b className="damage-num">
              {formatQty(chip.damage)}
              {limitText && <span className="damage-limit">{limitText}</span>}
            </b>
            {chip.level === 'lethal' && <span className="damage-mark">Lethal</span>}
          </span>
        );
      })}
    </div>
  );
}

export interface SeatCommandZoneProps {
  seatIndex: number;
  seatName: string;
  commanders: readonly CommanderView[];
  /** Every group in the command zone, of every seat. */
  command: readonly (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

export function SeatCommandZone({
  seatIndex,
  seatName,
  commanders,
  command,
  cardCache,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: SeatCommandZoneProps) {
  const slots = commanderSlots(commanders, command, seatIndex);
  const emblems = seatEmblems(command, seatIndex);

  return (
    <div
      className="seat-command-zone"
      aria-label={slots.length + emblems.length > 0 ? `${seatName}'s command zone` : undefined}
    >
      {emblems.map((emblem) => {
        const abilityCount =
          emblem.state.kind?.kind === 'token' ? emblem.state.kind.value.abilities.length : 0;
        // The zoom shows the card that made the emblem, whose text says what the emblem does.
        const sourceId =
          emblem.state.kind?.kind === 'token' ? emblem.state.kind.value.source : null;
        const source = sourceId ? cardCache[sourceId] : undefined;
        const zoomSrcs = source ? [cardImageUrl(source.defaultPrintingId, 0, 'display')] : [];
        const label = `Emblem with ${abilityCount.toString()} ${abilityCount === 1 ? 'ability' : 'abilities'}${source ? `, from ${source.name}` : ''}`;
        const notes = [source ? `Emblem from ${source.name}` : label];
        const zoom = (e: { currentTarget: HTMLElement }) => {
          onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect(), notes);
        };
        return (
          <div key={emblem.id} className="command-pile">
            <div
              className="command-emblem"
              tabIndex={0}
              role="img"
              aria-label={label}
              onMouseEnter={zoom}
              onFocus={zoom}
              onBlur={onLeaveCard}
              onMouseLeave={onLeaveCard}
              onContextMenu={(e) => {
                e.preventDefault();
                if (zoomSrcs.length > 0) {
                  onContextMenuCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
                }
              }}
            >
              <span className="command-emblem-mark">&#9670;</span>
            </div>
            <span className="command-caption">Emblem</span>
          </div>
        );
      })}
      {slots.map(({ commander, group }) => {
        const tax = taxOf(commander);
        const info = group ? getGroupCardInfo(group, cardCache) : null;
        const name = info?.name ?? cardCache[commander.cardId]?.name ?? 'Commander';
        const zoomSrcs = info ? zoomUrls(info) : [];
        const gridUrl = info?.printingId ? cardImageUrl(info.printingId, 0, 'grid') : null;
        const taxText = tax > 0 ? `, tax ${tax.toString()} more mana` : '';
        return (
          <div key={commander.commander} className="command-pile">
            <div
              className={group ? 'command-card' : 'command-card away'}
              data-commander={commander.commander}
              tabIndex={0}
              role="img"
              aria-label={
                group
                  ? `${name}, in ${seatName}'s command zone${taxText}`
                  : `${name}, not in the command zone`
              }
              title={
                group
                  ? `${name} in the command zone${tax > 0 ? `, tax +${tax.toString()}` : ''}`
                  : `${name} is not in the command zone`
              }
              onMouseEnter={(e) => {
                if (zoomSrcs.length > 0) {
                  onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
                }
              }}
              onFocus={(e) => {
                if (zoomSrcs.length > 0) {
                  onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
                }
              }}
              onBlur={onLeaveCard}
              onMouseLeave={onLeaveCard}
              onContextMenu={(e) => {
                e.preventDefault();
                if (zoomSrcs.length > 0) {
                  onContextMenuCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
                }
              }}
            >
              {group &&
                (gridUrl ? (
                  <img src={gridUrl} alt="" draggable={false} />
                ) : (
                  <span className="command-fallback">{name}</span>
                ))}
            </div>
            {/* Captioned like the library and graveyard piles beside it, with the tax in the
              caption, so the badge never covers the next pile. */}
            <span className="command-caption">
              Command
              {tax > 0 && (
                <span className="tax-badge" title={`Commander tax: ${tax.toString()} more mana`}>
                  +{tax}
                </span>
              )}
            </span>
          </div>
        );
      })}
    </div>
  );
}

export interface SeatCommanderInfoProps extends SeatCommanderDamageProps {
  /** Every group in the command zone, of every seat. */
  command: readonly (GroupView | Group)[];
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

/**
 * The commander part of a seat header: the command zone with the tax of each commander, and
 * the commander damage the seat has taken, a chip for each commander that dealt some.
 */
export function SeatCommanderInfo(props: SeatCommanderInfoProps) {
  return (
    <>
      <SeatCommanderDamage
        seatIndex={props.seatIndex}
        seatName={props.seatName}
        playerNames={props.playerNames}
        commanders={props.commanders}
        damageLimit={props.damageLimit}
        cardCache={props.cardCache}
      />
      <SeatCommandZone
        seatIndex={props.seatIndex}
        seatName={props.seatName}
        commanders={props.commanders}
        command={props.command}
        cardCache={props.cardCache}
        onHoverCard={props.onHoverCard}
        onLeaveCard={props.onLeaveCard}
        onContextMenuCard={props.onContextMenuCard}
      />
    </>
  );
}
