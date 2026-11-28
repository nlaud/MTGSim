import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { DamageAssignment } from '../../generated/DamageAssignment';
import type { DamageChoice } from '../../generated/DamageChoice';
import type { GroupId } from '../../generated/GroupId';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';

interface DamageAssignDialogProps {
  choices: DamageChoice[];
  /** The name of a creature on the battlefield. */
  nameOf: (id: GroupId) => string;
  /** The name of the player an attacker attacks. */
  playerName: (seat: number) => string;
  onConfirm: (assignments: DamageAssignment[]) => void;
}

/** Some copies of a blocker that each take the same damage, as the player typed them. */
interface Row {
  copies: string;
  each: string;
}

/** One attacker's division as the player types it. */
interface Draft {
  blockers: Row[][];
  player: string;
}

function draftOf(choice: DamageChoice): Draft {
  return {
    blockers: choice.suggested.blockers.map((b) =>
      b.split.map((c) => ({ copies: formatQty(c.copies), each: c.each.toString() })),
    ),
    player: choice.suggested.player.toString(),
  };
}

/** A whole number of damage that fits the engine, or null. */
function parseDamage(text: string): number | null {
  const n = parseCount(text);
  return n !== null && n <= 1_000_000_000n ? Number(n) : null;
}

/** What is wrong with a division, or null when it follows the rules. */
function problemOf(choice: DamageChoice, draft: Draft, attacker: string): string | null {
  let total = 0n;
  let allLethal = true;
  for (const [i, share] of choice.blockers.entries()) {
    let copies = 0n;
    for (const row of draft.blockers[i] ?? []) {
      const n = parseCount(row.copies);
      const each = parseDamage(row.each);
      if (n === null || each === null) return 'Enter whole numbers of 0 or more.';
      copies += n;
      total += n * BigInt(each);
      if (n > 0n && each < share.lethal) allLethal = false;
    }
    if (copies !== BigInt(share.copies)) {
      return `The groups of each blocker must add up to the creatures blocking each ${attacker}.`;
    }
  }
  const player = parseDamage(draft.player);
  if (player === null) return 'Enter whole numbers of 0 or more.';
  total += BigInt(player);
  const power = BigInt(choice.power);
  if (total !== power) {
    const left = power - total;
    return left > 0n
      ? `${attacker} has ${formatQty(left.toString())} damage left to assign.`
      : `${attacker} assigns ${formatQty((-left).toString())} damage too many.`;
  }
  if (player > 0 && !allLethal) {
    return 'Each blocker needs lethal damage before the rest tramples over.';
  }
  return null;
}

function assignmentOf(choice: DamageChoice, draft: Draft): DamageAssignment {
  return {
    attacker: choice.attacker,
    blockers: choice.blockers.map((share, i) => ({
      blocker: share.blocker,
      split: (draft.blockers[i] ?? []).map((row) => ({
        copies: (parseCount(row.copies) ?? 0n).toString(),
        each: parseDamage(row.each) ?? 0,
      })),
    })),
    player: parseDamage(draft.player) ?? 0,
  };
}

/**
 * Asks the attacking player how each attacker that has a choice divides its combat damage
 * (rules 510.1c and 702.19b): among the creatures blocking it, and with trample the player.
 * Each attacker of a pile divides its damage the same way among its own share of the
 * blockers, and the copies of one blocking pile can take different amounts. It starts from
 * the game's suggestion: lethal damage to each blocker in the order they blocked.
 */
export function DamageAssignDialog({
  choices,
  nameOf,
  playerName,
  onConfirm,
}: DamageAssignDialogProps) {
  const [drafts, setDrafts] = useState<Draft[]>(() => choices.map(draftOf));
  const problems = choices.map((choice, i) => {
    const draft = drafts[i];
    return draft ? problemOf(choice, draft, nameOf(choice.attacker)) : null;
  });
  const problem = problems.find((p) => p !== null) ?? null;

  const update = (i: number, change: (draft: Draft) => Draft) => {
    setDrafts((prev) => prev.map((d, j) => (j === i ? change(d) : d)));
  };
  const setRow = (i: number, b: number, r: number, change: Partial<Row>) => {
    update(i, (d) => ({
      ...d,
      blockers: d.blockers.map((rows, k) =>
        k === b ? rows.map((row, m) => (m === r ? { ...row, ...change } : row)) : rows,
      ),
    }));
  };

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (problem !== null) return;
    onConfirm(choices.map((choice, i) => assignmentOf(choice, drafts[i] ?? draftOf(choice))));
  };

  const input = (label: string, value: string, onChange: (v: string) => void) => (
    <input
      className="table-dialog-input damage-input"
      inputMode="numeric"
      autoComplete="off"
      aria-label={label}
      value={value}
      onFocus={(e) => {
        e.currentTarget.select();
      }}
      onChange={(e) => {
        onChange(e.target.value);
      }}
    />
  );

  return (
    <TableDialog
      title="Assign combat damage"
      subtitle="Divide each attacker's damage among the creatures blocking it."
      className="damage-dialog"
    >
      <form onSubmit={submit}>
        {choices.map((choice, i) => {
          const attacker = nameOf(choice.attacker);
          const draft = drafts[i] ?? draftOf(choice);
          const pile = BigInt(choice.attackers) > 1n;
          const traits = [
            `${choice.power.toString()} damage${pile ? ' each' : ''}`,
            choice.trample ? 'trample' : null,
            choice.deathtouch ? 'deathtouch' : null,
          ].filter(Boolean);
          return (
            <section
              key={choice.attacker}
              className="damage-choice"
              aria-label={`Damage of ${attacker}`}
            >
              <div className="damage-choice-head">
                <b>{pile ? `${formatQty(choice.attackers)} ${attacker}` : attacker}</b>
                <span className="damage-traits">{traits.join(', ')}</span>
                <button
                  type="button"
                  className="damage-reset"
                  onClick={() => {
                    update(i, () => draftOf(choice));
                  }}
                >
                  Suggested
                </button>
              </div>
              {choice.blockers.map((share, b) => {
                const blocker = nameOf(share.blocker);
                const rows = draft.blockers[b] ?? [];
                const many = BigInt(share.copies) > 1n;
                const who = many
                  ? `${formatQty(share.copies)} ${blocker}${pile ? ` on each ${attacker}` : ''}`
                  : blocker;
                return (
                  <div key={share.blocker} className="damage-target">
                    <div className="damage-target-head">
                      <span>{who}</span>
                      <span className="damage-lethal">
                        {share.lethal.toString()} is lethal{many ? ' to each' : ''}
                      </span>
                    </div>
                    {!many &&
                      input(`Damage to ${blocker}`, rows[0]?.each ?? '0', (v) => {
                        setRow(i, b, 0, { each: v, copies: '1' });
                      })}
                    {many &&
                      rows.map((row, r) => {
                        const group = rows.length > 1 ? `, group ${(r + 1).toString()}` : '';
                        return (
                          <div key={r} className="damage-split">
                            {input(`How many ${blocker}${group}`, row.copies, (v) => {
                              setRow(i, b, r, { copies: v });
                            })}
                            <span>take</span>
                            {input(`Damage to each ${blocker}${group}`, row.each, (v) => {
                              setRow(i, b, r, { each: v });
                            })}
                            <span>each</span>
                            {rows.length > 1 && (
                              <button
                                type="button"
                                className="damage-remove"
                                aria-label={`Remove ${blocker} group ${(r + 1).toString()}`}
                                onClick={() => {
                                  update(i, (d) => ({
                                    ...d,
                                    blockers: d.blockers.map((rs, k) =>
                                      k === b ? rs.filter((_, m) => m !== r) : rs,
                                    ),
                                  }));
                                }}
                              >
                                Remove
                              </button>
                            )}
                          </div>
                        );
                      })}
                    {many && (
                      <button
                        type="button"
                        className="damage-add"
                        onClick={() => {
                          update(i, (d) => ({
                            ...d,
                            blockers: d.blockers.map((rs, k) =>
                              k === b ? [...rs, { copies: '1', each: '0' }] : rs,
                            ),
                          }));
                        }}
                      >
                        Split {blocker} further
                      </button>
                    )}
                  </div>
                );
              })}
              {choice.trample && (
                <div className="damage-target">
                  <div className="damage-target-head">
                    <span>{playerName(choice.defenderSeat)}</span>
                    <span className="damage-lethal">tramples over</span>
                  </div>
                  {input(`Damage to ${playerName(choice.defenderSeat)}`, draft.player, (v) => {
                    update(i, (d) => ({ ...d, player: v }));
                  })}
                </div>
              )}
            </section>
          );
        })}
        <div className="modal-foot">
          <span className={problem === null ? 'modal-hint modal-note' : 'modal-hint'} role="status">
            {problem ?? 'All damage is assigned.'}
          </span>
          <span className="table-dialog-buttons">
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={problem !== null}
            >
              Assign damage
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}
