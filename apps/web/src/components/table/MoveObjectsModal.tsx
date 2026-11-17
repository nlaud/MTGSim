import { useState } from 'react';
import type { CSSProperties, SyntheticEvent } from 'react';
import type { MoveModalState } from './types';
import type { ZoneId } from '../../generated/ZoneId';
import { formatQty } from '../cardStackUtils';

interface MoveObjectsModalProps {
  modalState: MoveModalState;
  playerCount: number;
  playerNames: string[];
  onConfirm: (fromZone: ZoneId, toZone: ZoneId, groupId: number, qty: string) => void;
  onCancel: () => void;
}

export function MoveObjectsModal({
  modalState,
  playerCount,
  playerNames,
  onConfirm,
  onCancel,
}: MoveObjectsModalProps) {
  const [qtyInput, setQtyInput] = useState('1');
  const [targetZoneKind, setTargetZoneKind] = useState<
    'battlefield' | 'hand' | 'graveyard' | 'library' | 'exile'
  >('graveyard');
  const [targetSeat, setTargetSeat] = useState<number>(modalState.fromZone.seat ?? 0);

  const handleSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    const trimmed = qtyInput.replace(/,/g, '').trim();
    const cleanQty = trimmed !== '' ? trimmed : '1';

    let toZone: ZoneId;
    if (targetZoneKind === 'battlefield') {
      toZone = { kind: 'battlefield' };
    } else if (targetZoneKind === 'exile') {
      toZone = { kind: 'exile' };
    } else {
      toZone = { kind: targetZoneKind, seat: targetSeat };
    }

    let fromZone: ZoneId;
    if (modalState.fromZone.kind === 'battlefield') {
      fromZone = { kind: 'battlefield' };
    } else if (modalState.fromZone.kind === 'exile') {
      fromZone = { kind: 'exile' };
    } else {
      fromZone = {
        kind: modalState.fromZone.kind as 'hand' | 'graveyard' | 'library',
        seat: modalState.fromZone.seat ?? 0,
      };
    }

    onConfirm(fromZone, toZone, modalState.groupId, cleanQty);
  };

  const needsSeat =
    targetZoneKind === 'hand' || targetZoneKind === 'graveyard' || targetZoneKind === 'library';

  let popoverStyle: CSSProperties = {};
  if (modalState.anchorRect) {
    const popoverWidth = 240;
    const popoverHeight = 220;
    let top = modalState.anchorRect.bottom + 6;
    if (top + popoverHeight > window.innerHeight - 10) {
      top = Math.max(10, modalState.anchorRect.top - popoverHeight - 6);
    }
    let left = modalState.anchorRect.left;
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
          <b>Move {modalState.cardName}</b>
          <button type="button" className="close-btn" onClick={onCancel} aria-label="Close">
            &times;
          </button>
        </div>

        <form onSubmit={handleSubmit} className="move-form">
          <div className="form-row">
            <label htmlFor="move-qty">Quantity (max {formatQty(modalState.maxQty)})</label>
            <input
              id="move-qty"
              type="text"
              value={qtyInput}
              onChange={(e) => {
                setQtyInput(e.target.value);
              }}
              required
            />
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
            <button type="submit" className="btn-submit">
              Move
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
