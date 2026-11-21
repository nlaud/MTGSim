import { describe, expect, it } from 'vitest';
import { attachmentsByHost, tuckedIds } from './attachments';
import { permanent } from './testGroups';

describe('attachmentsByHost', () => {
  const host = permanent(1, 'host');
  const aura = permanent(2, 'aura', { attachedTo: 1 });
  const blade = permanent(3, 'blade', { attachedTo: 1 });
  const loose = permanent(4, 'loose');

  it('lists the attachments of each host in battlefield order', () => {
    const byHost = attachmentsByHost([host, aura, loose, blade]);
    expect(byHost.get(1)?.map((g) => g.id)).toEqual([2, 3]);
    expect(byHost.has(4)).toBe(false);
  });

  it('leaves an attachment without a host on the battlefield as a tile of its own', () => {
    const orphan = permanent(5, 'aura', { attachedTo: 99 });
    const byHost = attachmentsByHost([host, orphan]);
    expect(byHost.size).toBe(0);
    expect(tuckedIds(byHost).has(5)).toBe(false);
  });

  it('tucks every attachment of every host', () => {
    const other = permanent(6, 'host');
    const second = permanent(7, 'aura', { attachedTo: 6 });
    const byHost = attachmentsByHost([host, aura, other, second]);
    expect([...tuckedIds(byHost)].sort()).toEqual([2, 7]);
  });

  it('keeps a pile of attachments as one entry with its count', () => {
    const pile = permanent(8, 'aura', { attachedTo: 1 }, '12');
    const byHost = attachmentsByHost([host, pile]);
    expect(byHost.get(1)?.[0]?.qty).toBe('12');
  });
});
