import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';

type Permanent = GroupView | Group;

/**
 * The Auras, Equipment and other permanents attached to each host on the battlefield.
 * Only an attachment whose host is on the battlefield counts, so one without a host still
 * shows as a tile of its own.
 */
export function attachmentsByHost(battlefield: readonly Permanent[]): Map<GroupId, Permanent[]> {
  const hosts = new Set<GroupId>(battlefield.map((g) => g.id));
  const byHost = new Map<GroupId, Permanent[]>();
  for (const g of battlefield) {
    const host = g.state.attachedTo;
    if (host === null || host === g.id || !hosts.has(host)) continue;
    const list = byHost.get(host);
    if (list) list.push(g);
    else byHost.set(host, [g]);
  }
  return byHost;
}

/** The ids of the permanents that are drawn tucked under a host, not as tiles of their own. */
export function tuckedIds(byHost: ReadonlyMap<GroupId, readonly Permanent[]>): Set<GroupId> {
  const ids = new Set<GroupId>();
  for (const list of byHost.values()) {
    for (const g of list) ids.add(g.id);
  }
  return ids;
}
