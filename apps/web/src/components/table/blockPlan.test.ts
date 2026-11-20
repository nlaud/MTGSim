import { describe, expect, it } from 'vitest';
import type { Group } from '../../generated/Group';
import {
  attackersLeft,
  blockOfPart,
  blockParts,
  freeBlockers,
  removeBlock,
  toAssignments,
} from './blockPlan';
import type { PendingBlock } from './blockPlan';

const pile = (id: number, qty: string) => ({ id, qty }) as unknown as Group;
const block = (
  id: number,
  blocker: number,
  blockers: string,
  attacker: number,
  attackers: string,
  joins: number | null = null,
): PendingBlock => ({ id, blocker, blockers, attacker, attackers, joins });

describe('blockPlan', () => {
  // Four Squires (10) split three and one over two of three Ogres (20), and a Knight (30)
  // joins the Squires on the first Ogre.
  const blocks = [
    block(1, 10, '3', 20, '1'),
    block(2, 10, '1', 20, '1'),
    block(3, 30, '1', 20, '1', 1),
  ];

  it('names a joined block by its index for the game', () => {
    expect(toAssignments(blocks).map((b) => b.withBlock)).toEqual([null, null, 0]);
  });

  it('counts the blockers and attackers that are still free', () => {
    expect(freeBlockers(blocks, pile(10, '4'))).toBe(0n);
    expect(freeBlockers(blocks, pile(30, '2'))).toBe(1n);
    // The joining Knight takes no Ogre of its own.
    expect(attackersLeft(blocks, pile(20, '3'))).toBe(1n);
    expect(attackersLeft(blocks, pile(40, '1'))).toBe(1n);
  });

  it('splits a tile off for each block, on both sides', () => {
    const parts = blockParts(blocks, [pile(10, '4'), pile(20, '3'), pile(30, '2')]);
    expect(parts.get(10)).toEqual([
      { key: 'block-1', qty: '3', role: 'block' },
      { key: 'block-2', qty: '1', role: 'block' },
    ]);
    expect(parts.get(20)).toEqual([
      { key: 'blocked-1', qty: '1', role: 'blocked' },
      { key: 'blocked-2', qty: '1', role: 'blocked' },
    ]);
    expect(parts.get(30)).toEqual([{ key: 'block-3', qty: '1', role: 'block' }]);
    expect(blockOfPart(parts.get(20)?.[1])).toBe(2);
    expect(blockOfPart({ key: 'attack', qty: '1', role: 'attack' })).toBeNull();
  });

  it('keeps a single attacker in one tile', () => {
    const parts = blockParts([block(1, 10, '1', 20, '1')], [pile(20, '1')]);
    expect(parts.get(20)).toBeUndefined();
  });

  it('hands the attackers of a removed block to the first block that joined it', () => {
    const more = [...blocks, block(4, 50, '1', 20, '1', 1)];
    expect(removeBlock(more, 1)).toEqual([
      block(2, 10, '1', 20, '1'),
      block(3, 30, '1', 20, '1'),
      block(4, 50, '1', 20, '1', 3),
    ]);
    expect(removeBlock(blocks, 2)).toEqual([blocks[0], blocks[2]]);
  });
});
