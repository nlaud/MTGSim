import { useLayoutEffect, useRef, useState } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { StackText } from '../../generated/StackText';
import { formatQty } from '../cardStackUtils';
import { getGroupCardInfo } from './types';
import { kindKey } from './zoneAnimation';
import { STACK_HEAD_PX as HEAD_PX, stackLinkPath } from './arrowGeometry';
import { formatCardText, summarizeEffects } from './abilitySummary';
import { castNotes } from './castNotes';

interface StackPanelProps {
  stack: (GroupView | Group)[];
  /** The rules text of the abilities on the stack. */
  texts?: StackText[] | undefined;
  /** The permanents, so an ability shows the art of the permanent it comes from. */
  battlefield?: (GroupView | Group)[] | undefined;
  tokenArt?: Record<string, string | null> | undefined;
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
  texts = [],
  battlefield = [],
  tokenArt = {},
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
        next.push({ key: `${from.toString()}>${to.toString()}`, d: stackLinkPath(a, b) });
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
                {/* The head keeps its size whatever the line width, and its tip is the end. */}
                <marker
                  id="stack-link-head"
                  markerUnits="userSpaceOnUse"
                  markerWidth={HEAD_PX}
                  markerHeight={HEAD_PX}
                  refX={HEAD_PX}
                  refY={HEAD_PX / 2}
                  orient="auto"
                >
                  <polygon
                    points={`0 0, ${HEAD_PX.toString()} ${(HEAD_PX / 2).toString()}, 0 ${HEAD_PX.toString()}`}
                  />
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
            const kindObj = group.state.kind;
            const abilityData = kindObj?.kind === 'ability' ? kindObj.value : null;
            const kindLabel = abilityData
              ? abilityData.kind === 'activated'
                ? 'Activated'
                : 'Triggered'
              : null;

            const sourceCardId = abilityData?.sourceCardId;
            const sourceCard = sourceCardId ? cardCache[sourceCardId] : null;
            // The engine names the source of every ability, also one that a rule creates.
            const entryText = texts.find((entry) => entry.groupId === group.id);
            const sourceName = sourceCard?.name ?? entryText?.sourceName ?? null;

            const info = getGroupCardInfo(group, cardCache);
            const controllerName =
              playerNames[group.state.controller] ??
              `Seat ${(group.state.controller + 1).toString()}`;

            // An ability of a permanent shows the name and art that permanent has now, which are the
            // copied ones for a copy.
            const sourcePermanent = abilityData
              ? battlefield.find((g) => g.id === abilityData.sourceGroupId)
              : undefined;
            const sourceInfo = sourcePermanent
              ? getGroupCardInfo(sourcePermanent, cardCache, tokenArt)
              : null;
            const displayName = formatCardText(sourceInfo?.name ?? sourceName ?? info.name);
            const printingId =
              sourceInfo?.printingId ?? sourceCard?.defaultPrintingId ?? info.printingId;
            const artFace = sourceInfo?.printingId ? (sourceInfo.faceIndex ?? 0) : 0;
            const artUrl = printingId ? cardImageUrl(printingId, artFace, 'art') : null;
            // An ability that a rule creates, such as the one of the monarch, has no card to show.
            const hasCard = !abilityData || sourceCard != null || sourcePermanent !== undefined;
            const hasMultiple = group.qty !== '1';
            const targetable = onTargetEntry !== undefined && legalTargetIds.includes(group.id);
            const effectSummary = abilityData
              ? formatCardText(
                  entryText?.text ?? summarizeEffects(abilityData.effects),
                  displayName,
                )
              : null;
            const notes = castNotes(group);

            return (
              <div
                key={group.id}
                className={['stk', targetable && 'target-legal', !hasCard && 'stk-no-art']
                  .filter(Boolean)
                  .join(' ')}
                data-stack-group-id={group.id.toString()}
                data-kind={kindKey(group.state.kind)}
                role={targetable ? 'button' : undefined}
                tabIndex={targetable ? 0 : undefined}
                aria-label={targetable ? `Target ${displayName}` : undefined}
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
                  <img src={artUrl} alt={displayName} />
                ) : (
                  hasCard && <div className="stk-ph">{displayName.slice(0, 2)}</div>
                )}
                <div className="stk-content">
                  <div className="stk-head-row">
                    {kindLabel && (
                      <span className={`stk-badge stk-badge-${kindLabel.toLowerCase()}`}>
                        {kindLabel}
                      </span>
                    )}
                    <b>
                      {displayName}
                      {hasMultiple && <span className="stk-count"> x{formatQty(group.qty)}</span>}
                    </b>
                  </div>
                  {effectSummary && (
                    <div className="stk-effect" title={effectSummary}>
                      {effectSummary}
                    </div>
                  )}
                  {notes.length > 0 && (
                    <div className="stk-notes">
                      {notes.map((note) => (
                        <span key={note} className="stk-note">
                          {note}
                        </span>
                      ))}
                    </div>
                  )}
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
