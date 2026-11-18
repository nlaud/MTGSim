import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { GroupId } from '../../generated/GroupId';
import type { Qty } from '../../generated/Qty';

interface AttackPileModalProps {
  groupId: GroupId;
  groupName: string;
  maxQty: Qty;
  defenders: number[];
  playerNames: string[];
  initialQty?: Qty;
  initialDefender?: number;
  onConfirm: (groupId: GroupId, qty: Qty, defender: number) => void;
  onCancel: () => void;
}

export function AttackPileModal({
  groupId,
  groupName,
  maxQty,
  defenders,
  playerNames,
  initialQty,
  initialDefender,
  onConfirm,
  onCancel,
}: AttackPileModalProps) {
  const [qty, setQty] = useState<string>(initialQty ?? maxQty);
  const [defender, setDefender] = useState<number>(initialDefender ?? defenders[0] ?? 0);

  const handleMax = () => {
    setQty(maxQty);
  };

  const handleSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    const cleanQty = qty.replace(/,/g, '').trim();
    if (cleanQty !== '' && cleanQty !== '0') {
      onConfirm(groupId, cleanQty, defender);
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Attack with pile">
      <div className="modal-content attack-pile-modal">
        <h3>Attack with {groupName}</h3>
        <p className="pile-avail-note">Total available: {maxQty}</p>
        <form onSubmit={handleSubmit}>
          <div className="form-group">
            <label htmlFor="attack-qty-input">Quantity to attack:</label>
            <div className="qty-row">
              <input
                id="attack-qty-input"
                type="text"
                className="qty-field"
                value={qty}
                onChange={(e) => {
                  setQty(e.target.value);
                }}
                autoFocus
                required
              />
              <button type="button" className="max-btn" onClick={handleMax}>
                Max
              </button>
            </div>
          </div>

          {defenders.length > 1 && (
            <div className="form-group">
              <label htmlFor="defender-select">Attack which defender:</label>
              <select
                id="defender-select"
                value={defender}
                onChange={(e) => {
                  setDefender(parseInt(e.target.value, 10));
                }}
              >
                {defenders.map((d) => (
                  <option key={d} value={d}>
                    {playerNames[d] ?? `Seat ${(d + 1).toString()}`}
                  </option>
                ))}
              </select>
            </div>
          )}

          <div className="modal-actions">
            <button type="button" className="cancel-btn" onClick={onCancel}>
              Cancel
            </button>
            <button type="submit" className="confirm-btn">
              Attack ({qty})
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
