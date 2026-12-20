import { describe, expect, it } from 'vitest';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import { findDraws, findRedeals } from './drawAnimation';
import { permanent } from './testGroups';

function pile(qty: string): Group[] {
  return [permanent(1, 'test-card', {}, qty)];
}

function view(players: { library: string; hand: string }[]): FullView {
  return {
    players: players.map((p, seat) => ({
      seat,
      life: '20',
      library: pile(p.library),
      hand: pile(p.hand),
      graveyard: [],
    })),
  } as unknown as FullView;
}

describe('findDraws', () => {
  it('finds the seat that drew and how many cards', () => {
    const before = view([
      { library: '40', hand: '7' },
      { library: '40', hand: '7' },
    ]);
    const after = view([
      { library: '40', hand: '7' },
      { library: '38', hand: '9' },
    ]);
    expect(findDraws(before, after)).toEqual([{ seat: 1, count: 2 }]);
  });

  it('sees no draw in a mulligan, which shuffles the hand back first', () => {
    const before = view([{ library: '33', hand: '7' }]);
    const after = view([{ library: '33', hand: '7' }]);
    expect(findDraws(before, after)).toEqual([]);
  });

  it('flies at most five cards for a huge draw', () => {
    const before = view([{ library: '1000000000000', hand: '0' }]);
    const after = view([{ library: '0', hand: '1000000000000' }]);
    expect(findDraws(before, after)).toEqual([{ seat: 0, count: 5 }]);
  });

  it('ignores a library that shrank without the hand growing, such as a mill', () => {
    const before = view([{ library: '40', hand: '7' }]);
    const after = view([{ library: '37', hand: '7' }]);
    expect(findDraws(before, after)).toEqual([]);
  });
});

describe('findRedeals', () => {
  const hand = (...ids: number[]): Group[] =>
    ids.map((id) => permanent(id, `card-${id.toString()}`));
  const seatView = (seat: number, ids: number[], library = '33') =>
    ({ seat, life: '20', library: pile(library), hand: hand(...ids), graveyard: [] }) as never;
  const view = (...players: unknown[]) => ({ players }) as unknown as FullView;

  it('finds a seat whose whole hand went back to the library and was dealt again', () => {
    const before = view(seatView(0, [1, 2, 3]), seatView(1, [4, 5, 6]));
    const after = view(seatView(0, [7, 8, 9]), seatView(1, [4, 5, 6]));
    expect(findRedeals(before, after)).toEqual([{ seat: 0, count: 3 }]);
  });

  it('finds both seats when both take a mulligan', () => {
    const before = view(seatView(0, [1, 2]), seatView(1, [3, 4]));
    const after = view(seatView(0, [5, 6]), seatView(1, [7, 8]));
    expect(findRedeals(before, after).map((r) => r.seat)).toEqual([0, 1]);
  });

  it('is not a redeal when a card was drawn, or when a card of the hand stayed', () => {
    const before = view(seatView(0, [1, 2]));
    expect(findRedeals(before, view(seatView(0, [5, 6], '32')))).toEqual([]);
    expect(findRedeals(before, view(seatView(0, [1, 6])))).toEqual([]);
  });

  it('flies at most seven cards of a big hand', () => {
    const ids = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    const before = view(seatView(0, ids));
    const after = view(
      seatView(
        0,
        ids.map((id) => id + 10),
      ),
    );
    expect(findRedeals(before, after)).toEqual([{ seat: 0, count: 7 }]);
  });
});
