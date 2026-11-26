import { useState } from 'react';
import type { DragEvent } from 'react';
import type { TriggerGroupView } from '../../generated/TriggerGroupView';
import { formatQty } from '../cardStackUtils';
import { formatCardText } from './abilitySummary';
import { TableDialog } from './TableDialog';
import { useSpaceConfirms } from './useSpaceConfirms';

interface TriggerOrderDialogProps {
  groups: TriggerGroupView[];
  onConfirm: (order: number[]) => void;
}

export function TriggerOrderDialog({ groups, onConfirm }: TriggerOrderDialogProps) {
  const [order, setOrder] = useState<number[]>(() => groups.map((_, i) => i));
  const [draggedIdx, setDraggedIdx] = useState<number | null>(null);

  const handleConfirm = () => {
    onConfirm(order);
  };

  useSpaceConfirms();

  const moveUp = (pos: number) => {
    if (pos <= 0) return;
    setOrder((prev) => {
      const next = [...prev];
      const from = next[pos];
      const to = next[pos - 1];
      if (from !== undefined && to !== undefined) {
        next[pos - 1] = from;
        next[pos] = to;
      }
      return next;
    });
  };

  const moveDown = (pos: number) => {
    if (pos >= order.length - 1) return;
    setOrder((prev) => {
      const next = [...prev];
      const from = next[pos];
      const to = next[pos + 1];
      if (from !== undefined && to !== undefined) {
        next[pos + 1] = from;
        next[pos] = to;
      }
      return next;
    });
  };

  const handleDragStart = (e: DragEvent<HTMLDivElement>, pos: number) => {
    setDraggedIdx(pos);
    e.dataTransfer.effectAllowed = 'move';
  };

  const handleDragOver = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
  };

  const handleDrop = (e: DragEvent<HTMLDivElement>, dropPos: number) => {
    e.preventDefault();
    if (draggedIdx === null || draggedIdx === dropPos) return;
    setOrder((prev) => {
      const next = [...prev];
      const [item] = next.splice(draggedIdx, 1);
      if (item !== undefined) {
        next.splice(dropPos, 0, item);
      }
      return next;
    });
    setDraggedIdx(null);
  };

  return (
    <TableDialog
      title="Order Simultaneous Triggers"
      subtitle="Top of the list resolves last (put on stack first). Bottom resolves first."
      className="trigger-order-dialog"
    >
      <div className="trigger-order-body">
        <div className="trigger-order-list" role="list">
          {order.map((origIdx, pos) => {
            const group = groups[origIdx];
            if (!group) return null;
            const sourceName = formatCardText(group.sourceName);
            const abilityText = formatCardText(group.text, sourceName);
            const isTop = pos === 0;
            const isBottom = pos === order.length - 1;
            const isMulti = group.qty !== '1';

            return (
              <div
                key={origIdx}
                className="trigger-order-item"
                draggable
                onDragStart={(e) => {
                  handleDragStart(e, pos);
                }}
                onDragOver={handleDragOver}
                onDrop={(e) => {
                  handleDrop(e, pos);
                }}
                role="listitem"
                aria-label={`Position ${(pos + 1).toString()}: ${sourceName}: ${abilityText}${isMulti ? ` x${formatQty(group.qty)}` : ''}`}
              >
                <div className="trigger-drag-handle" title="Drag to reorder" aria-hidden="true">
                  ⋮⋮
                </div>
                <div className="trigger-order-info">
                  <div className="trigger-order-name">
                    <b>{sourceName}</b>
                    {isMulti && <span className="trigger-qty"> x{formatQty(group.qty)}</span>}
                  </div>
                  <div className="trigger-order-text">{abilityText}</div>
                  <div className="trigger-order-timing">
                    {isTop && <span className="timing-tag tag-last">Resolves last</span>}
                    {isBottom && <span className="timing-tag tag-first">Resolves first</span>}
                    {!isTop && !isBottom && (
                      <span className="timing-tag tag-mid">
                        Resolves #{(order.length - pos).toString()}
                      </span>
                    )}
                  </div>
                </div>
                <div className="trigger-order-buttons">
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={isTop}
                    onClick={() => {
                      moveUp(pos);
                    }}
                    aria-label={`Move ${sourceName} up: ${abilityText}`}
                  >
                    ▲ Up
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={isBottom}
                    onClick={() => {
                      moveDown(pos);
                    }}
                    aria-label={`Move ${sourceName} down: ${abilityText}`}
                  >
                    ▼ Down
                  </button>
                </div>
              </div>
            );
          })}
        </div>

        <div className="modal-foot">
          <span className="modal-hint" role="status" />
          <span className="table-dialog-buttons">
            <button
              type="button"
              className="btn2 pri"
              data-space-primary="true"
              data-sound="confirm"
              onClick={handleConfirm}
              aria-label="Confirm trigger order"
            >
              Confirm
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </div>
    </TableDialog>
  );
}
