import type { ChangeEvent } from 'react';
import type { Phase } from '../../generated/Phase';
import type { Step } from '../../generated/Step';
import type { PointOfView } from './types';

interface SecondBarProps {
  turnNumber: number;
  activePlayer: number;
  playerCount: number;
  playerNames?: string[];
  phase: Phase;
  step: Step;
  pov: PointOfView;
  onPovChange: (pov: PointOfView) => void;
  hidePov?: boolean | undefined;
  /** Whether it is day or night; none while the game has neither (rule 732.1). */
  dayNight?: 'day' | 'night' | null | undefined;
}

export function SecondBar({
  turnNumber,
  activePlayer,
  playerCount,
  playerNames = [],
  phase,
  step,
  pov,
  onPovChange,
  hidePov = false,
  dayNight = null,
}: SecondBarProps) {
  const activeName = playerNames[activePlayer] ?? `Seat ${(activePlayer + 1).toString()}`;

  const handleSelectChange = (e: ChangeEvent<HTMLSelectElement>) => {
    const val = e.target.value;
    if (val === 'sandbox') {
      onPovChange('sandbox');
    } else {
      onPovChange(parseInt(val, 10));
    }
  };

  return (
    <div className="second-bar" role="toolbar" aria-label="Turn and phase controls">
      <span
        key={`${turnNumber.toString()}-${activePlayer.toString()}`}
        className="turn turn-label"
        aria-label={turnNumber <= 0 ? 'Mulligans' : `Turn ${turnNumber.toString()}, ${activeName}`}
      >
        {turnNumber <= 0 ? 'Mulligans' : `Turn ${turnNumber.toString()} - ${activeName}`}
      </span>

      <div className="phase" aria-label="Turn phases">
        {/* Beginning */}
        <span className={phase === 'beginning' ? 'on' : ''}>
          Beginning
          {phase === 'beginning' && (
            <span className="steps" aria-label="Beginning steps">
              <span className={step === 'untap' ? 'now' : ''}>Untap</span>
              <span className={step === 'upkeep' ? 'now' : ''}>Upkeep</span>
              <span className={step === 'draw' ? 'now' : ''}>Draw</span>
            </span>
          )}
        </span>

        {/* Main 1 */}
        <span className={phase === 'preCombatMain' ? 'on' : ''}>Main 1</span>

        {/* Combat */}
        <span className={phase === 'combat' ? 'on' : ''}>
          Combat
          {phase === 'combat' && (
            <span className="steps" aria-label="Combat steps">
              <span className={step === 'beginningOfCombat' ? 'now' : ''}>Begin</span>
              <span className={step === 'declareAttackers' ? 'now' : ''}>Attackers</span>
              <span className={step === 'declareBlockers' ? 'now' : ''}>Blockers</span>
              <span className={step === 'combatDamage' ? 'now' : ''}>Damage</span>
              <span className={step === 'endOfCombat' ? 'now' : ''}>End</span>
            </span>
          )}
        </span>

        {/* Main 2 */}
        <span className={phase === 'postCombatMain' ? 'on' : ''}>Main 2</span>

        {/* Ending */}
        <span className={phase === 'ending' ? 'on' : ''}>
          Ending
          {phase === 'ending' && (
            <span className="steps" aria-label="Ending steps">
              <span className={step === 'endStep' ? 'now' : ''}>End step</span>
              <span className={step === 'cleanup' ? 'now' : ''}>Cleanup</span>
            </span>
          )}
        </span>
      </div>

      {dayNight !== null && (
        <span
          className={`day-night ${dayNight}`}
          role="status"
          aria-label={`It is ${dayNight}`}
          title={
            dayNight === 'day'
              ? 'It is day: it becomes night if the player who just had a turn cast no spells'
              : 'It is night: it becomes day if the player who just had a turn cast two or more spells'
          }
        >
          <span className="day-night-icon" aria-hidden="true" />
          {dayNight === 'day' ? 'Day' : 'Night'}
        </span>
      )}

      <div className="bar-spacer" />

      {!hidePov && (
        <label className="pov-control">
          <select
            aria-label="Point of view"
            value={pov === 'sandbox' ? 'sandbox' : pov.toString()}
            onChange={handleSelectChange}
          >
            {Array.from({ length: playerCount }, (_, i) => {
              const name = playerNames[i] ?? `Seat ${(i + 1).toString()}`;
              return (
                <option key={i} value={i.toString()}>
                  {name}
                </option>
              );
            })}
            <option value="sandbox">Sandbox - see everything</option>
          </select>
        </label>
      )}
    </div>
  );
}
