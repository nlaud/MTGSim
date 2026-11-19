import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { CardType } from '../../generated/CardType';
import type { TokenDef } from '../../generated/TokenDef';

interface SandboxPanelProps {
  playerCount: number;
  playerNames: string[];
  decisionIndex: number;
  onCreateTokens: (seat: number, definition: TokenDef, qty: string) => void;
  onRewind: (upto: number) => void;
}

export function SandboxPanel({
  playerCount,
  playerNames,
  decisionIndex,
  onCreateTokens,
  onRewind,
}: SandboxPanelProps) {
  // Token creation form state
  const [tokenName, setTokenName] = useState('Insect');
  const [tokenSeat, setTokenSeat] = useState(0);
  const [isCreature, setIsCreature] = useState(true);
  const [power, setPower] = useState('1');
  const [toughness, setToughness] = useState('1');
  const [qty, setQty] = useState('1');

  // Rewind slider state
  const [sliderVal, setSliderVal] = useState<number>(decisionIndex);
  // Keep slider in sync with decisionIndex when not dragging
  const [isDragging, setIsDragging] = useState(false);

  const displaySliderVal = isDragging ? sliderVal : decisionIndex;

  const handleCreateSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    const cardTypes: CardType[] = [];
    if (isCreature) {
      cardTypes.push('creature');
    }
    const p = isCreature && power.trim() !== '' ? parseInt(power, 10) : null;
    const t = isCreature && toughness.trim() !== '' ? parseInt(toughness, 10) : null;

    const trimmedName = tokenName.trim();
    const def: TokenDef = {
      name: trimmedName !== '' ? trimmedName : 'Token',
      cardTypes,
      supertypes: [],
      subtypes: [],
      colors: [],
      power: p !== null && !isNaN(p) ? p : null,
      toughness: t !== null && !isNaN(t) ? t : null,
      keywords: [],
      source: null,
    };

    const trimmedQty = qty.replace(/,/g, '').trim();
    const cleanQty = trimmedQty !== '' ? trimmedQty : '1';
    onCreateTokens(tokenSeat, def, cleanQty);
  };

  const handleSliderRelease = () => {
    setIsDragging(false);
    if (sliderVal !== decisionIndex) {
      onRewind(sliderVal);
    }
  };

  return (
    <div className="sandbox-panel" aria-label="Sandbox tools">
      <h4>Sandbox tools</h4>

      {/* Token Creator */}
      <form onSubmit={handleCreateSubmit} className="sandbox-form" aria-label="Create tokens">
        <div className="sandbox-section-title">Create Tokens</div>

        <div className="form-row">
          <label htmlFor="token-name">Name</label>
          <input
            id="token-name"
            type="text"
            value={tokenName}
            onChange={(e) => {
              setTokenName(e.target.value);
            }}
            placeholder="Token name"
            required
          />
        </div>

        <div className="form-row">
          <label htmlFor="token-seat">Seat</label>
          <select
            id="token-seat"
            value={tokenSeat}
            onChange={(e) => {
              setTokenSeat(parseInt(e.target.value, 10));
            }}
          >
            {Array.from({ length: playerCount }, (_, i) => (
              <option key={i} value={i}>
                {playerNames[i] ?? `Seat ${(i + 1).toString()}`}
              </option>
            ))}
          </select>
        </div>

        <div className="form-row checkbox-row">
          <label>
            <input
              type="checkbox"
              checked={isCreature}
              onChange={(e) => {
                setIsCreature(e.target.checked);
              }}
            />
            Creature
          </label>
        </div>

        {isCreature && (
          <div className="form-row pt-row">
            <div>
              <label htmlFor="token-p">P</label>
              <input
                id="token-p"
                type="number"
                value={power}
                onChange={(e) => {
                  setPower(e.target.value);
                }}
              />
            </div>
            <span>/</span>
            <div>
              <label htmlFor="token-t">T</label>
              <input
                id="token-t"
                type="number"
                value={toughness}
                onChange={(e) => {
                  setToughness(e.target.value);
                }}
              />
            </div>
          </div>
        )}

        <div className="form-row">
          <label htmlFor="token-qty">Quantity</label>
          <input
            id="token-qty"
            type="text"
            value={qty}
            onChange={(e) => {
              setQty(e.target.value);
            }}
            placeholder="e.g. 1000000000000"
            required
          />
        </div>

        <button type="submit" className="sandbox-btn">
          Create tokens
        </button>
      </form>

      {/* Rewind Slider */}
      <div className="sandbox-rewind" aria-label="Rewind game">
        <div className="sandbox-section-title">
          Rewind ({displaySliderVal.toString()} / {decisionIndex.toString()})
        </div>
        <input
          type="range"
          min={0}
          max={decisionIndex}
          value={displaySliderVal}
          onChange={(e) => {
            setIsDragging(true);
            setSliderVal(parseInt(e.target.value, 10));
          }}
          onMouseUp={handleSliderRelease}
          onTouchEnd={handleSliderRelease}
          onKeyUp={handleSliderRelease}
          aria-label="Rewind decision index slider"
        />
      </div>
    </div>
  );
}
