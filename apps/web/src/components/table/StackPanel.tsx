import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import { formatQty } from '../cardStackUtils';
import { getGroupCardInfo } from './types';

interface StackPanelProps {
  stack: (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  playerNames: string[];
  onHoverEntry?: ((group: (GroupView | Group) | null) => void) | undefined;
  /** Stack entries that the spell or ability being cast may target, such as for a counterspell. */
  legalTargetIds?: GroupId[] | undefined;
  onTargetEntry?: ((group: GroupView | Group) => void) | undefined;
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

  return (
    <div className="stack-panel">
      <h4>Stack - top first</h4>
      {stack.length === 0 ? (
        <div className="stack-empty">Empty</div>
      ) : (
        <div className="stack-list">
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
                role={targetable ? 'button' : undefined}
                tabIndex={targetable ? 0 : undefined}
                aria-label={targetable ? `Target ${info.name}` : undefined}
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
