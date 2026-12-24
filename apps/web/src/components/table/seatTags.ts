import type { KeywordAbility } from '../../generated/KeywordAbility';
import { keywordLabel } from './keywordLabels';
import type { SeatTag } from './SeatBattlefield';

const MAX_SPEED = 4;

interface TagView {
  players: readonly {
    controlledBy: number | null;
    castsNoMoreSpells?: boolean;
    citysBlessing?: boolean;
    enduringStory?: boolean;
    speed?: number | null;
  }[];
  monarch?: number | null;
  initiative?: number | null;
  playerKeywords?: readonly (readonly KeywordAbility[])[];
}

export function seatTagsOf(
  view: TagView,
  seat: number,
  names: readonly string[],
  auras: readonly string[] = [],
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
  if (view.players[seat]?.citysBlessing) {
    tags.push({
      kind: 'citys-blessing',
      text: "City's blessing",
      title: `${nameOf(seat)} has the city's blessing for the rest of the game`,
    });
  }
  if (view.players[seat]?.enduringStory) {
    tags.push({
      kind: 'enduring-story',
      text: 'Enduring story',
      title: `${nameOf(seat)} has an enduring story for the rest of the game`,
    });
  }
  const speed = view.players[seat]?.speed ?? null;
  if (speed !== null) {
    tags.push({
      kind: 'speed',
      text: speed >= MAX_SPEED ? 'Max speed' : `Speed ${speed.toString()}`,
      title:
        speed >= MAX_SPEED
          ? `${nameOf(seat)} has max speed`
          : `${nameOf(seat)} has speed ${speed.toString()}. It goes up by 1, once in each of their turns, when an opponent loses life`,
    });
  }
  if (view.players[seat]?.castsNoMoreSpells) {
    tags.push({
      kind: 'epic',
      text: 'Casts no spells',
      title: `${nameOf(seat)} can't cast spells for the rest of the game`,
    });
  }
  for (const label of new Set((view.playerKeywords?.[seat] ?? []).map(keywordLabel))) {
    tags.push({
      kind: 'keyword',
      text: label,
      title: `${nameOf(seat)} has ${label.charAt(0).toLowerCase()}${label.slice(1)}`,
    });
  }
  const counts = new Map<string, number>();
  for (const aura of auras) counts.set(aura, (counts.get(aura) ?? 0) + 1);
  for (const [aura, count] of counts) {
    const text = count > 1 ? `${aura} x${count.toString()}` : aura;
    tags.push({
      kind: 'enchanted',
      text: `✦ ${text}`,
      title: `${nameOf(seat)} is enchanted by ${text}`,
    });
  }
  return tags;
}
