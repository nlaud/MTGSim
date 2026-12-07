import type { SeatTag } from './SeatBattlefield';

/** What the seat header needs to know about the game. */
interface TagView {
  players: readonly { controlledBy: number | null; radCounters?: number }[];
  monarch?: number | null;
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
  const rad = view.players[seat]?.radCounters ?? 0;
  if (rad > 0) {
    tags.push({
      kind: 'rad',
      text: `Rad ${rad.toString()}`,
      title: `${nameOf(seat)} has ${rad.toString()} rad counters: at the start of their precombat main phase they mill that many cards and lose 1 life for each nonland card`,
    });
  }
  return tags;
}
