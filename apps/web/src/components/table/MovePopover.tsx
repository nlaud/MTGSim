import { useEffect, useState } from 'react';
import type { CSSProperties, SyntheticEvent } from 'react';
import type { MovePopoverState } from './types';
import type { ZoneId } from '../../generated/ZoneId';
import { checkTypedCount, formatQty } from '../cardStackUtils';

interface MovePopoverProps {
  popoverState: MovePopoverState;
  playerCount: number;
  playerNames: string[];
  onConfirm: (fromZone: ZoneId, toZone: ZoneId, groupId: number, qty: string) => void;
  onCancel: () => void;
}

export function MovePopover({
  popoverState,
  playerCount,
  playerNames,
  onConfirm,
  onCancel,
}: MovePopoverProps) {
  const [qtyInput, setQtyInput] = useState('1');
  const [qtyError, setQtyError] = useState<string | null>(null);
  const [targetZoneKind, setTargetZoneKind] = useState<
    'battlefield' | 'hand' | 'graveyard' | 'library' | 'exile'
  >('graveyard');
  const [targetSeat, setTargetSeat] = useState<number>(popoverState.fromZone.seat ?? 0);

  // Escape closes the form, as it closes every window over the table.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      onCancel();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, [onCancel]);

  const handleSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    // A wrong count keeps the form open and says what is wrong.
    const { qty: cleanQty, error } = checkTypedCount(qtyInput, popoverState.maxQty);
    if (cleanQty === null) {
      setQtyError(error);
      return;
    }

    let toZone: ZoneId;
    if (targetZoneKind === 'battlefield') {
      toZone = { kind: 'battlefield' };
    } else if (targetZoneKind === 'exile') {
      toZone = { kind: 'exile' };
    } else {
      toZone = { kind: targetZoneKind, seat: targetSeat };
    }

    let fromZone: ZoneId;
    if (popoverState.fromZone.kind === 'battlefield') {
      fromZone = { kind: 'battlefield' };
    } else if (popoverState.fromZone.kind === 'exile') {
      fromZone = { kind: 'exile' };
    } else {
      fromZone = {
        kind: popoverState.fromZone.kind as 'hand' | 'graveyard' | 'library',
        seat: popoverState.fromZone.seat ?? 0,
      };
    }

    onConfirm(fromZone, toZone, popoverState.groupId, cleanQty);
  };

  const needsSeat =
    targetZoneKind === 'hand' || targetZoneKind === 'graveyard' || targetZoneKind === 'library';

  let popoverStyle: CSSProperties = {};
  if (popoverState.anchorRect) {
    const popoverWidth = 240;
    const popoverHeight = 220;
    let top = popoverState.anchorRect.bottom + 6;
    if (top + popoverHeight > window.innerHeight - 10) {
      top = Math.max(10, popoverState.anchorRect.top - popoverHeight - 6);
    }
    let left = popoverState.anchorRect.left;
    if (left + popoverWidth > window.innerWidth - 10) {
      left = Math.max(10, window.innerWidth - popoverWidth - 10);
    }
    popoverStyle = {
      position: 'fixed',
      top: `${Math.round(top).toString()}px`,
      left: `${Math.round(left).toString()}px`,
      zIndex: 60,
    };
  }

  return (
    <div className="popover-backdrop" onClick={onCancel}>
      <div
        className="move-popover"
        style={popoverStyle}
        onClick={(e) => {
          e.stopPropagation();
        }}
        role="dialog"
        aria-label="Move card"
      >
        <div className="modal-header">
          <b>Move {popoverState.cardName}</b>
          <button type="button" className="close-btn" onClick={onCancel} aria-label="Close">
            &times;
          </button>
        </div>

        <form onSubmit={handleSubmit} className="move-form">
          <div className="form-row">
            <label htmlFor="move-qty">Quantity (max {formatQty(popoverState.maxQty)})</label>
            <input
              id="move-qty"
              type="text"
              value={qtyInput}
              aria-invalid={qtyError !== null}
              aria-describedby={qtyError ? 'move-qty-error' : undefined}
              onChange={(e) => {
                setQtyInput(e.target.value);
                setQtyError(null);
              }}
            />
            {qtyError && (
              <p id="move-qty-error" className="form-error" role="alert">
                {qtyError}
              </p>
            )}
          </div>

          <div className="form-row">
            <label htmlFor="move-zone">Destination Zone</label>
            <select
              id="move-zone"
              value={targetZoneKind}
              onChange={(e) => {
                setTargetZoneKind(
                  e.target.value as 'battlefield' | 'hand' | 'graveyard' | 'library' | 'exile',
                );
              }}
            >
              <option value="graveyard">Graveyard</option>
              <option value="hand">Hand</option>
              <option value="battlefield">Battlefield</option>
              <option value="library">Library</option>
              <option value="exile">Exile</option>
            </select>
          </div>

          {needsSeat && (
            <div className="form-row">
              <label htmlFor="move-seat">Seat</label>
              <select
                id="move-seat"
                value={targetSeat}
                onChange={(e) => {
                  setTargetSeat(parseInt(e.target.value, 10));
                }}
              >
                {Array.from({ length: playerCount }, (_, i) => (
                  <option key={i} value={i}>
                    {playerNames[i] ?? `Seat ${(i + 1).toString()}`}
                  </option>
                ))}
              </select>
            </div>
          )}

          <div className="modal-actions">
            <button type="button" className="btn-cancel" onClick={onCancel}>
              Cancel
            </button>
            <button type="submit" className="btn-submit" data-sound="confirm">
              Move
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
