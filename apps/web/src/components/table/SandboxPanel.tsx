import { useState } from 'react';
import { checkTypedCount } from '../cardStackUtils';
import type { SyntheticEvent } from 'react';
import type { CardType } from '../../generated/CardType';
import type { KeywordId } from '../../generated/KeywordId';
import type { TokenDef } from '../../generated/TokenDef';

interface SandboxPanelProps {
  playerCount: number;
  playerNames: string[];
  decisionIndex: number;
  onCreateTokens: (seat: number, definition: TokenDef, qty: string) => void;
  onRewind: (upto: number) => void;
}

/** The keywords a creature token can have, in the order the form lists them. */
const TOKEN_KEYWORDS: [KeywordId, string][] = [
  ['flying', 'Flying'],
  ['reach', 'Reach'],
  ['trample', 'Trample'],
  ['deathtouch', 'Deathtouch'],
  ['firstStrike', 'First strike'],
  ['doubleStrike', 'Double strike'],
  ['menace', 'Menace'],
  ['lifelink', 'Lifelink'],
  ['vigilance', 'Vigilance'],
  ['haste', 'Haste'],
  ['defender', 'Defender'],
  ['hexproof', 'Hexproof'],
  ['shroud', 'Shroud'],
  ['indestructible', 'Indestructible'],
];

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
  const [qtyError, setQtyError] = useState<string | null>(null);
  const [keywords, setKeywords] = useState<KeywordId[]>([]);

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
      keywords: isCreature
        ? TOKEN_KEYWORDS.map(([k]) => k).filter((k) => keywords.includes(k))
        : [],
      abilities: [],
      manaCost: null,
      source: null,
    };

    const { qty: cleanQty, error } = checkTypedCount(qty);
    if (cleanQty === null) {
      setQtyError(error);
      return;
    }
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

        {isCreature && (
          <fieldset className="form-row token-keywords">
            <legend>Keywords</legend>
            <div className="token-keyword-list">
              {TOKEN_KEYWORDS.map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className="token-keyword"
                  aria-pressed={keywords.includes(id)}
                  onClick={() => {
                    setKeywords((prev) =>
                      prev.includes(id) ? prev.filter((k) => k !== id) : [...prev, id],
                    );
                  }}
                >
                  {label}
                </button>
              ))}
            </div>
          </fieldset>
        )}

        <div className="form-row">
          <label htmlFor="token-qty">Quantity</label>
          <input
            id="token-qty"
            type="text"
            value={qty}
            aria-invalid={qtyError !== null}
            aria-describedby={qtyError ? 'token-qty-error' : undefined}
            onChange={(e) => {
              setQty(e.target.value);
              setQtyError(null);
            }}
            placeholder="e.g. 1000000000000"
          />
          {qtyError && (
            <p id="token-qty-error" className="form-error" role="alert">
              {qtyError}
            </p>
          )}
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
