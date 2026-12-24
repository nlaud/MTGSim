import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { StackText } from '../../generated/StackText';
import { formatQty } from '../cardStackUtils';
import { getGroupCardInfo, zoomUrls } from './types';
import type { CardZoomHandler } from './types';
import { kindKey } from './zoneAnimation';
import { STACK_HEAD_PX as HEAD_PX, stackLinkPath } from './arrowGeometry';
import { formatCardText, summarizeEffects } from './abilitySummary';
import { castNotes } from './castNotes';
import { KEYWORD_NAMES } from './keywordNames';

interface StackPanelProps {
  stack: (GroupView | Group)[];
  texts?: StackText[] | undefined;
  splitSecond?: readonly GroupId[] | undefined;
  battlefield?: (GroupView | Group)[] | undefined;
  tokenArt?: Record<string, string | null> | undefined;
  cardCache: Record<string, CardDetail>;
  playerNames: string[];
  onHoverEntry?: ((group: (GroupView | Group) | null) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  legalTargetIds?: GroupId[] | undefined;
  onTargetEntry?: ((group: GroupView | Group) => void) | undefined;
}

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
  splitSecond = [],
  battlefield = [],
  tokenArt = {},
  cardCache,
  playerNames,
  onHoverEntry,
  onHoverCard,
  onLeaveCard,
  legalTargetIds = [],
  onTargetEntry,
}: StackPanelProps) {
  const topFirst = stack;
  const targetNames = (group: GroupView | Group) => stackTargetsTitle(group, stack, cardCache);

  const links = useMemo(() => {
    const onStack = new Set(stack.map((g) => g.id));
    return stack.flatMap((g) =>
      g.state.targets
        .filter((t) => t.kind === 'object' && onStack.has(t.value))
        .map((t) => ({ from: g.id, to: t.value })),
    );
  }, [stack]);
  const hoveredId = useRef<GroupId | null>(null);
  useEffect(() => {
    if (hoveredId.current !== null && !stack.some((g) => g.id === hoveredId.current)) {
      hoveredId.current = null;
      onHoverEntry?.(null);
      onLeaveCard?.();
    }
  }, [stack, onHoverEntry, onLeaveCard]);
  const listRef = useRef<HTMLDivElement>(null);
  const [paths, setPaths] = useState<{ key: string; d: string }[]>([]);
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list || links.length === 0) {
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
  }, [links]);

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
            const entryText = texts.find((entry) => entry.groupId === group.id);
            const sourceName = entryText?.sourceName ?? sourceCard?.name ?? null;

            const info = getGroupCardInfo(group, cardCache);
            const controllerName =
              playerNames[group.state.controller] ??
              `Seat ${(group.state.controller + 1).toString()}`;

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
            const hasCard = !abilityData || sourceCard != null || sourcePermanent !== undefined;
            const hasMultiple = group.qty !== '1';
            const targetable = onTargetEntry !== undefined && legalTargetIds.includes(group.id);
            const effectSummary = abilityData
              ? formatCardText(
                  entryText?.text ?? summarizeEffects(abilityData.effects),
                  displayName,
                )
              : null;
            const notes = [
              ...(splitSecond.includes(group.id) ? [KEYWORD_NAMES.splitSecond] : []),
              ...castNotes(group),
            ];
            const zoomSrcs = sourceInfo
              ? zoomUrls(sourceInfo)
              : sourceCard
                ? [cardImageUrl(sourceCard.defaultPrintingId, 0, 'display')]
                : zoomUrls(info);

            return (
              <div
                key={group.id}
                className={[
                  'stk',
                  targetable && 'target-legal',
                  !hasCard && !artUrl && 'stk-no-art',
                ]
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
                onMouseEnter={(e) => {
                  hoveredId.current = group.id;
                  onHoverEntry?.(group);
                  onHoverCard?.(zoomSrcs, e.currentTarget.getBoundingClientRect());
                }}
                onMouseLeave={() => {
                  hoveredId.current = null;
                  onHoverEntry?.(null);
                  onLeaveCard?.();
                }}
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
