import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import { formatQty } from '../cardStackUtils';
import { getGroupCardInfo } from './types';

interface StackPanelProps {
  stack: (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  playerNames: string[];
}

export function StackPanel({ stack, cardCache, playerNames }: StackPanelProps) {
  return (
    <div className="stack-panel">
      <h4>Stack - top first</h4>
      {stack.length === 0 ? (
        <div className="stack-empty">Empty</div>
      ) : (
        <div className="stack-list">
          {stack.map((group) => {
            const info = getGroupCardInfo(group, cardCache);
            const controllerName =
              playerNames[group.state.controller] ??
              `Seat ${(group.state.controller + 1).toString()}`;
            const artUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'art') : null;
            const hasMultiple = group.qty !== '1';

            return (
              <div key={group.id} className="stk">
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
