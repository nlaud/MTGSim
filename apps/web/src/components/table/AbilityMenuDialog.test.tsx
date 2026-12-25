import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { GroupView } from '../../generated/GroupView';
import type { PriorityAction } from '../../generated/PriorityAction';
import { AbilityMenuDialog } from './AbilityMenuDialog';
import { permanentActions, type CardActionContext } from './cardActions';

function sampleGroup(overrides: Partial<GroupView['state']> = {}, qty = '1'): GroupView {
  return {
    id: 10,
    qty,
    pinned: false,
    state: {
      kind: { kind: 'card', value: 'sage-id' },
      owner: 0,
      controller: 0,
      tapped: false,
      faceDown: false,
      currentFace: 0,
      unlocked: 0,
      classLevel: 0,
      solved: false,
      prepared: false,
      faceDownWard: false,
      doors: [],
      turnUpCosts: [],
      flipped: false,
      merged: [],
      chosenColors: [],
      summoningSick: false,
      counters: { loyalty: '3' },
      stickers: [],
      currentName: null,
      markedDamage: 0,
      effectivePower: null,
      effectiveToughness: null,
      effectiveKeywords: [],
      appliedEffects: [],
      targets: [],
      attacking: null,
      band: null,
      blocking: null,
      attachedTo: null,
      attachedToPlayer: null,
      protector: null,
      sector: null,
      storedDieRolls: [],
      trace: [],
      abilities: [
        {
          activated: {
            costs: [{ loyalty: 1n }],
            effects: [{ draw: { count: { fixed: '1' }, player: 'you' } }],
            is_mana_ability: false,
            restrictions: [],
            keyword: null,
          },
        },
        {
          activated: {
            costs: [{ loyalty: -2n }],
            effects: [
              {
                dealDamage: {
                  amount: { fixed: '2' },
                  target: { target: { filter: 'anyTarget', count: 1, chooser: 'controller' } },
                },
              },
            ],
            is_mana_ability: false,
            restrictions: [],
            keyword: null,
          },
        },
      ],
      cardTypes: ['planeswalker'],
      typesInPlay: true,
      supertypes: [],
      subtypes: [],
      colors: [],
      xValue: null,
      chosenModes: [],
      optionalCostsPaid: [],
      isCopy: false,
      isFused: false,
      spliced: [],
      castFor: null,
      foretold: false,
      plotted: false,
      warped: false,
      commander: null,
      goadedBy: [],
      detained: false,
      saddled: false,
      monstrous: false,
      renowned: false,
      exertedBy: [],
      ringBearer: false,
      suspected: false,
      unearthed: false,
      paired: null,
      harnessed: false,
      hauntedBy: [],
      encodedBy: [],
      regenerationShields: 0,
      ...overrides,
    },
  };
}

const legal = (...indexes: number[]): PriorityAction[] =>
  indexes.map((abilityIndex) => ({
    kind: 'activateAbility',
    groupId: 10,
    abilityIndex,
    qty: '1',
    isManaAbility: false,
  }));

function renderMenu(group: GroupView, context: Partial<CardActionContext>) {
  const onChoose = vi.fn();
  render(
    <AbilityMenuDialog
      group={group}
      cardName="Synthetic Sage"
      actions={permanentActions(group, {
        cardName: 'Synthetic Sage',
        legalActions: [],
        isPriority: true,
        ...context,
      })}
      onChoose={onChoose}
      onClose={vi.fn()}
    />,
  );
  return onChoose;
}

describe('AbilityMenuDialog', () => {
  it('renders abilities with costs and effects, and runs the one clicked', () => {
    const onChoose = renderMenu(sampleGroup(), { legalActions: legal(0, 1) });
    expect(screen.getByText('Abilities: Synthetic Sage')).toBeInTheDocument();
    expect(screen.getByText('[+1]')).toBeInTheDocument();
    expect(screen.getByText('Draw 1 card')).toBeInTheDocument();
    expect(screen.getByText('[-2]')).toBeInTheDocument();
    fireEvent.click(screen.getByText('Deal 2 damage'));
    expect(onChoose).toHaveBeenCalledWith(
      expect.objectContaining({ run: { kind: 'ability', abilityIndex: 1 } }),
      '1',
    );
  });

  it('shows no loyalty label on loyalty abilities', () => {
    renderMenu(sampleGroup(), { legalActions: legal(0, 1) });
    expect(screen.queryByText(/loyalty/i)).not.toBeInTheDocument();
    expect(document.querySelector('.ability-badge')).toBeNull();
  });

  it('greys out an ability that cannot be used, with the reason', () => {
    const onChoose = renderMenu(sampleGroup({ counters: { loyalty: '1' } }), {
      legalActions: legal(0),
    });
    const entry = screen.getByRole('button', { name: /Deal 2 damage \(Not enough loyalty\)/ });
    expect(entry).toBeDisabled();
    expect(entry).toHaveTextContent('Not enough loyalty');
    fireEvent.click(entry);
    expect(onChoose).not.toHaveBeenCalled();
  });

  it('asks how many of a pile act, and Enter takes the first ability', () => {
    const onChoose = renderMenu(sampleGroup({}, '5'), { legalActions: legal(0) });
    const qtyInput = screen.getByLabelText(/quantity to activate/i);
    expect(qtyInput).toHaveValue('1');
    expect(qtyInput).toHaveFocus();
    fireEvent.change(qtyInput, { target: { value: '3' } });
    fireEvent.click(screen.getByText('Draw 1 card'));
    expect(onChoose).toHaveBeenLastCalledWith(expect.anything(), '3');
    fireEvent.change(qtyInput, { target: { value: '9' } });
    fireEvent.keyDown(qtyInput, { key: 'Enter' });
    expect(onChoose).toHaveBeenLastCalledWith(
      expect.objectContaining({ run: { kind: 'ability', abilityIndex: 0 } }),
      '5',
    );
  });

  it('says the reason the engine gives for an ability it does not allow', () => {
    renderMenu(sampleGroup(), {
      legalActions: legal(1),
      blockedAbilities: [{ groupId: 10, abilityIndex: 0, reason: 'oncePerTurn' }],
    });
    expect(
      screen.getByRole('button', { name: /Draw 1 card \(Only one loyalty ability per turn\)/ }),
    ).toBeDisabled();
  });

  it('puts an emptied quantity back to 1, and Enter does nothing while it is empty', () => {
    const onChoose = renderMenu(sampleGroup({}, '5'), { legalActions: legal(0) });
    const qtyInput = screen.getByLabelText(/quantity to activate/i);
    fireEvent.change(qtyInput, { target: { value: '' } });
    fireEvent.keyDown(qtyInput, { key: 'Enter' });
    expect(onChoose).not.toHaveBeenCalled();
    fireEvent.blur(qtyInput);
    expect(qtyInput).toHaveValue('1');
  });
});
