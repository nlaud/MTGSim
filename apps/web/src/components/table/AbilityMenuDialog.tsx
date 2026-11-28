import { useState } from 'react';
import type { ChangeEvent, KeyboardEvent } from 'react';
import type { Ability } from '../../generated/Ability';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { PriorityAction } from '../../generated/PriorityAction';
import type { Qty } from '../../generated/Qty';
import type { Step } from '../../generated/Step';
import { formatQty } from '../cardStackUtils';
import { abilityKindLabel, formatCardText, formatCosts, summarizeEffects } from './abilitySummary';
import { TableDialog } from './TableDialog';

interface AbilityMenuDialogProps {
  group: GroupView | Group;
  cardName: string;
  legalActions: PriorityAction[];
  isPriority: boolean;
  step?: Step | undefined;
  isOwnTurn?: boolean | undefined;
  isStackEmpty?: boolean | undefined;
  onActivate: (groupId: GroupId, abilityIndex: number, qty: Qty) => void;
  onClose: () => void;
}

interface AbilityItem {
  index: number;
  kindLabel: string;
  costText: string;
  effectText: string;
  isLegal: boolean;
  disabledReason: string | null;
}

export function AbilityMenuDialog({
  group,
  cardName,
  legalActions,
  isPriority,
  isOwnTurn = true,
  isStackEmpty = true,
  onActivate,
  onClose,
}: AbilityMenuDialogProps) {
  const isPile = group.qty !== '1';
  const [qty, setQty] = useState('1');
  const [selectedAbilityIndex, setSelectedAbilityIndex] = useState<number | null>(null);

  const abilities: Ability[] = 'abilities' in group.state ? group.state.abilities : [];
  const effectiveKeywords = 'effectiveKeywords' in group.state ? group.state.effectiveKeywords : [];
  const items: AbilityItem[] = abilities.flatMap((ab: Ability, idx: number) => {
    if (!('activated' in ab)) {
      return [];
    }
    const act = ab.activated;
    const kindLabel = abilityKindLabel(ab);
    const costText = formatCardText(formatCosts(act.costs), cardName);
    const effectText = formatCardText(summarizeEffects(act.effects), cardName);

    const isLegal = legalActions.some(
      (a) => a.kind === 'activateAbility' && a.groupId === group.id && a.abilityIndex === idx,
    );

    let disabledReason: string | null = null;
    if (!isLegal) {
      if (!isPriority) {
        disabledReason = 'Not your priority';
      } else if (kindLabel === 'Loyalty') {
        const minus = act.costs.find(
          (c) => typeof c === 'object' && 'loyalty' in c && c.loyalty < 0n,
        );
        const curLoyalty = Number(group.state.counters.loyalty ?? '0');
        if (
          minus &&
          typeof minus === 'object' &&
          'loyalty' in minus &&
          curLoyalty < Number(-minus.loyalty)
        ) {
          disabledReason = 'Not enough loyalty';
        } else if (!isOwnTurn || !isStackEmpty) {
          disabledReason = 'Sorcery speed only';
        } else {
          disabledReason = 'Only one loyalty ability per turn';
        }
      } else if (kindLabel === 'Crew') {
        disabledReason = 'Not enough untapped creature power to crew';
      } else if (act.costs.includes('tap') && group.state.tapped) {
        disabledReason = 'Already tapped';
      } else if (
        act.costs.includes('tap') &&
        group.state.summoningSick &&
        !effectiveKeywords.includes('haste')
      ) {
        disabledReason = 'Summoning sick';
      } else if (
        act.restrictions.some((r) => r === 'sorcerySpeed') &&
        (!isOwnTurn || !isStackEmpty)
      ) {
        disabledReason = 'Sorcery speed only';
      } else {
        disabledReason = 'Cannot pay cost';
      }
    }

    return [
      {
        index: idx,
        kindLabel,
        costText,
        effectText,
        isLegal,
        disabledReason,
      },
    ];
  });

  const defaultSelected = items.find((i) => i.isLegal)?.index ?? items[0]?.index ?? null;
  const selectedIndex = selectedAbilityIndex ?? defaultSelected;

  const handleQtyChange = (e: ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value.replace(/\D/g, '');
    if (raw === '') {
      setQty('');
      return;
    }
    // A pile can hold more than a number can count exactly, so the limit is checked as a BigInt.
    const max = BigInt(group.qty);
    const n = BigInt(raw);
    setQty((n < 1n ? 1n : n > max ? max : n).toString());
  };

  const handleActivate = (abilityIndex: number) => {
    const sendQty = isPile ? (qty.trim() === '' ? '1' : qty) : '1';
    onActivate(group.id, abilityIndex, sendQty);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === ' ' || e.key === 'Enter') {
      const target =
        selectedIndex !== null ? items.find((i) => i.index === selectedIndex && i.isLegal) : null;
      const toRun = target ?? items.find((i) => i.isLegal);
      if (toRun) {
        e.preventDefault();
        handleActivate(toRun.index);
      }
    }
  };

  return (
    <TableDialog
      title={`Abilities: ${cardName}`}
      subtitle={isPile ? `Pile of ${formatQty(group.qty)} permanents` : ''}
      onCancel={onClose}
    >
      <div className="ability-menu" onKeyDown={handleKeyDown}>
        {isPile && (
          <div className="ability-qty-row">
            <label htmlFor="ability-pile-qty">Activate for quantity:</label>
            <input
              id="ability-pile-qty"
              type="text"
              inputMode="numeric"
              pattern="[0-9]*"
              value={qty}
              onChange={handleQtyChange}
              className="ability-qty-input"
              aria-label="Quantity to activate"
            />
            <span className="ability-qty-max">of {formatQty(group.qty)}</span>
          </div>
        )}

        {items.length === 0 ? (
          <div className="ability-empty">No activatable abilities.</div>
        ) : (
          <div className="ability-list" role="list">
            {items.map((item) => (
              <div
                key={item.index}
                className={`ability-item ${item.isLegal ? 'legal' : 'disabled'} ${selectedIndex === item.index ? 'selected' : ''}`}
                onClick={() => {
                  setSelectedAbilityIndex(item.index);
                  if (item.isLegal) {
                    handleActivate(item.index);
                  }
                }}
                role="button"
                tabIndex={item.isLegal ? 0 : -1}
                aria-disabled={!item.isLegal}
                aria-label={`${item.kindLabel === 'Loyalty' ? '' : `${item.kindLabel} `}ability: ${item.costText}: ${item.effectText}${item.disabledReason ? ` (${item.disabledReason})` : ''}`}
              >
                <div className="ability-head">
                  {item.kindLabel !== 'Loyalty' && (
                    <span className={`ability-badge badge-${item.kindLabel.toLowerCase()}`}>
                      {item.kindLabel}
                    </span>
                  )}
                  <span className="ability-cost">{item.costText}</span>
                </div>
                <div className="ability-effect">{item.effectText}</div>
                {item.disabledReason && (
                  <div className="ability-disabled-reason" aria-live="polite">
                    {item.disabledReason}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}

        <div className="ability-dialog-actions">
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            Cancel (Esc)
          </button>
        </div>
      </div>
    </TableDialog>
  );
}
