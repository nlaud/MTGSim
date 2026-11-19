import { useLayoutEffect, useRef, useState } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import { formatQty } from '../cardStackUtils';
import { getGroupCardInfo } from './types';
import { kindKey } from './zoneAnimation';

interface StackPanelProps {
  stack: (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  playerNames: string[];
  onHoverEntry?: ((group: (GroupView | Group) | null) => void) | undefined;
  /** Stack entries that the spell or ability being cast may target, such as for a counterspell. */
  legalTargetIds?: GroupId[] | undefined;
  onTargetEntry?: ((group: GroupView | Group) => void) | undefined;
}

/** Names what a stack entry targets on the stack, for its tooltip. */
function stackTargetsTitle(
  group: GroupView | Group,
  stack: (GroupView | Group)[],
  cardCache: Record<string, CardDetail>,
): string | undefined {
  const names = group.state.targets.flatMap((t) => {
    if (t.kind !== 'object') return [];
    const target = stack.find((g) => g.id === t.value);
    return target ? [getGroupCardInfo(target, cardCache).name] : [];
  });
  return names.length > 0 ? `Targets ${names.join(', ')}` : undefined;
}

export function StackPanel({
  stack,
  cardCache,
  playerNames,
  onHoverEntry,
  legalTargetIds = [],
  onTargetEntry,
}: StackPanelProps) {
  // The game lists the stack top first (index 0 resolves next), as the panel shows it.
  const topFirst = stack;
  const targetNames = (group: GroupView | Group) => stackTargetsTitle(group, stack, cardCache);

  // Entries that target other entries, such as a counterspell and the spell it counters.
  const onStack = new Set(stack.map((g) => g.id));
  const links = stack.flatMap((g) =>
    g.state.targets
      .filter((t) => t.kind === 'object' && onStack.has(t.value))
      .map((t) => ({ from: g.id, to: t.value })),
  );
  const listRef = useRef<HTMLDivElement>(null);
  const [paths, setPaths] = useState<{ key: string; d: string }[]>([]);
  const linkKey = links.map((l) => `${l.from.toString()}>${l.to.toString()}`).join(',');
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list || linkKey === '') {
      setPaths([]);
      return;
    }
    const measure = () => {
      const box = list.getBoundingClientRect();
      const middle = (id: GroupId) => {
        const el = list.querySelector<HTMLElement>(`[data-stack-group-id="${id.toString()}"]`);
        if (!el) return null;
        const r = el.getBoundingClientRect();
        return { x: r.right - box.left, y: r.top - box.top + r.height / 2 };
      };
      const next: { key: string; d: string }[] = [];
      for (const { from, to } of links) {
        const a = middle(from);
        const b = middle(to);
        if (!a || !b) continue;
        // Each arrow bows out into the gutter, further the more entries it spans, so nested
        // arrows do not cross.
        const bow = 8 + Math.min(Math.abs(b.y - a.y) / 12, 10);
        const x = a.x + 2;
        next.push({
          key: `${from.toString()}>${to.toString()}`,
          d: `M ${x.toFixed(1)} ${a.y.toFixed(1)} C ${(x + bow).toFixed(1)} ${a.y.toFixed(1)}, ${(x + bow).toFixed(1)} ${b.y.toFixed(1)}, ${(x + 3).toFixed(1)} ${b.y.toFixed(1)}`,
        });
      }
      setPaths(next);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    return () => {
      observer.disconnect();
    };
    // linkKey stands for the links, which are rebuilt on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [linkKey]);

  return (
    <div className="stack-panel">
      <h4>Stack - top first</h4>
      {stack.length === 0 ? (
        <div className="stack-empty">Empty</div>
      ) : (
        <div ref={listRef} className={links.length > 0 ? 'stack-list has-links' : 'stack-list'}>
          {links.length > 0 && (
            <svg className="stack-links" aria-hidden="true">
              <defs>
                <marker
                  id="stack-link-head"
                  markerWidth="7"
                  markerHeight="7"
                  refX="5"
                  refY="3"
                  orient="auto"
                >
                  <polygon points="0 0, 7 3, 0 6" />
                </marker>
              </defs>
              {paths.map((p) => (
                <path
                  key={p.key}
                  className="stack-link"
                  d={p.d}
                  markerEnd="url(#stack-link-head)"
                />
              ))}
            </svg>
          )}
          {topFirst.map((group) => {
            const info = getGroupCardInfo(group, cardCache);
            const controllerName =
              playerNames[group.state.controller] ??
              `Seat ${(group.state.controller + 1).toString()}`;
            const artUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'art') : null;
            const hasMultiple = group.qty !== '1';
            const targetable = onTargetEntry !== undefined && legalTargetIds.includes(group.id);

            return (
              <div
                key={group.id}
                className={targetable ? 'stk target-legal' : 'stk'}
                data-stack-group-id={group.id.toString()}
                data-kind={kindKey(group.state.kind)}
                role={targetable ? 'button' : undefined}
                tabIndex={targetable ? 0 : undefined}
                aria-label={targetable ? `Target ${info.name}` : undefined}
                title={targetNames(group)}
                onClick={
                  targetable
                    ? () => {
                        onTargetEntry(group);
                      }
                    : undefined
                }
                onKeyDown={
                  targetable
                    ? (e) => {
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          onTargetEntry(group);
                        }
                      }
                    : undefined
                }
                onMouseEnter={() => onHoverEntry?.(group)}
                onMouseLeave={() => onHoverEntry?.(null)}
              >
                {artUrl ? (
                  <img src={artUrl} alt={info.name} />
                ) : (
                  <div className="stk-ph">{info.name.slice(0, 2)}</div>
                )}
                <div>
                  <b>
                    {info.name}
                    {hasMultiple && <span className="stk-count"> x{formatQty(group.qty)}</span>}
                  </b>
                  <small>{controllerName}</small>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
