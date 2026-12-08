import type { SeatTag } from './SeatBattlefield';

/** What the seat header needs to know about the game. */
interface TagView {
  players: readonly { controlledBy: number | null }[];
  monarch?: number | null;
  initiative?: number | null;
}

/** The designations that show in the header of a seat. */
export function seatTagsOf(
  view: TagView,
  seat: number,
  names: readonly string[],
): readonly SeatTag[] {
  const tags: SeatTag[] = [];
  const nameOf = (s: number) => names[s] ?? `Seat ${(s + 1).toString()}`;
  const controller = view.players[seat]?.controlledBy ?? null;
  if (controller !== null) {
    tags.push({
      kind: 'controlled',
      text: `Controlled by ${nameOf(controller)}`,
      title: `${nameOf(controller)} makes every choice of ${nameOf(seat)} this turn`,
    });
  }
  if (view.monarch === seat) {
    tags.push({
      kind: 'monarch',
      text: '♛ Monarch',
      title: `${nameOf(seat)} is the monarch: they draw a card at the beginning of their end step, and a creature that deals combat damage to them takes the crown`,
    });
  }
  if (view.initiative === seat) {
    tags.push({
      kind: 'initiative',
      text: '⚑ Initiative',
      title: `${nameOf(seat)} has the initiative`,
    });
  }
  return tags;
}
