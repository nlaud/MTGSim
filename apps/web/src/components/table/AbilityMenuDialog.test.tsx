import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { GroupView } from '../../generated/GroupView';
import type { PriorityAction } from '../../generated/PriorityAction';
import type { ManaCost } from '../../generated/ManaCost';
import { AbilityMenuDialog } from './AbilityMenuDialog';

const oneMana: ManaCost = {
  generic: 1,
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green: 0,
  colorless: 0,
  hybrid: [],
  phyrexian: [],
  snow: 0,
  x: 0,
};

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
      unlocked: 0,
      classLevel: 0,
      solved: false,
      prepared: false,
      faceDownWard: false,
      doors: [],
      flipped: false,
      merged: [],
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
      blocking: null,
      attachedTo: null,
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
      kickerPaid: false,
      castWithFlashback: false,
      commander: null,
      ...overrides,
    },
  };
}

describe('AbilityMenuDialog', () => {
  it('renders abilities with costs and effects', () => {
    const group = sampleGroup();
    const legal: PriorityAction[] = [
      { kind: 'activateAbility', groupId: 10, abilityIndex: 0, qty: '1', isManaAbility: false },
      { kind: 'activateAbility', groupId: 10, abilityIndex: 1, qty: '1', isManaAbility: false },
    ];
    render(
      <AbilityMenuDialog
        group={group}
        cardName="Synthetic Sage"
        legalActions={legal}
        isPriority={true}
        onActivate={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    expect(screen.getByText('Abilities: Synthetic Sage')).toBeInTheDocument();
    expect(screen.getByText('[+1]')).toBeInTheDocument();
    expect(screen.getByText('[-2]')).toBeInTheDocument();
    expect(screen.getByText('Draw 1 card')).toBeInTheDocument();
    expect(screen.getByText('Deal 2 damage')).toBeInTheDocument();
  });

  it('shows no loyalty label on loyalty abilities', () => {
    const legal: PriorityAction[] = [
      { kind: 'activateAbility', groupId: 10, abilityIndex: 0, qty: '1', isManaAbility: false },
      { kind: 'activateAbility', groupId: 10, abilityIndex: 1, qty: '1', isManaAbility: false },
    ];
    render(
      <AbilityMenuDialog
        group={sampleGroup()}
        cardName="Synthetic Sage"
        legalActions={legal}
        isPriority={true}
        onActivate={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(screen.queryByText(/loyalty/i)).not.toBeInTheDocument();
    expect(document.querySelector('.ability-badge')).toBeNull();
    expect(screen.getByText('[+1]')).toBeInTheDocument();
  });

  it('greys out disabled abilities with reason', () => {
    const group = sampleGroup();
    // Only ability 0 is legal; ability 1 is disabled
    const legal: PriorityAction[] = [
      { kind: 'activateAbility', groupId: 10, abilityIndex: 0, qty: '1', isManaAbility: false },
    ];
    render(
      <AbilityMenuDialog
        group={group}
        cardName="Synthetic Sage"
        legalActions={legal}
        isPriority={true}
        onActivate={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    const items = screen.getAllByRole('button');
    const disabledItem = items.find((el) => el.getAttribute('aria-disabled') === 'true');
    expect(disabledItem).toBeDefined();
    expect(disabledItem).toHaveClass('disabled');
  });

  it('provides a quantity field for piles and sends chosen qty', () => {
    const group = sampleGroup({}, '5');
    const legal: PriorityAction[] = [
      { kind: 'activateAbility', groupId: 10, abilityIndex: 0, qty: '5', isManaAbility: false },
    ];
    const onActivate = vi.fn();
    render(
      <AbilityMenuDialog
        group={group}
        cardName="Synthetic Sage"
        legalActions={legal}
        isPriority={true}
        onActivate={onActivate}
        onClose={vi.fn()}
      />,
    );

    const qtyInput = screen.getByLabelText(/quantity to activate/i);
    expect(qtyInput).toHaveValue('1');

    fireEvent.change(qtyInput, { target: { value: '3' } });
    expect(qtyInput).toHaveValue('3');

    // Click the first ability
    fireEvent.click(screen.getByText('Draw 1 card'));
    expect(onActivate).toHaveBeenCalledWith(10, 0, '3');
  });
  it('lists only the abilities of the face that is up', () => {
    // A transformed permanent: the view holds the back face single ability at index 0.
    const backFace = sampleGroup({
      currentFace: 1,
      counters: {},
      abilities: [
        {
          activated: {
            costs: ['tap'],
            effects: [{ draw: { count: { fixed: '2' }, player: 'you' } }],
            is_mana_ability: false,
            restrictions: [],
          },
        },
      ],
    });
    const onActivate = vi.fn();
    const legal: PriorityAction[] = [
      { kind: 'activateAbility', groupId: 10, abilityIndex: 0, qty: '1', isManaAbility: false },
    ];
    render(
      <AbilityMenuDialog
        group={backFace}
        cardName="Back Face"
        legalActions={legal}
        isPriority
        onActivate={onActivate}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getAllByText(/Draw 2 cards/i).length).toBeGreaterThan(0);
    expect(screen.queryByText(/loyalty/i)).not.toBeInTheDocument();
  });

  it('offers to pay to ignore a static ability, also of another player', () => {
    const onSpecial = vi.fn();
    const group = sampleGroup({
      controller: 1,
      abilities: [
        {
          specialAction: { ignorePreviousStatic: { cost: [{ mana: oneMana }], any_player: true } },
        },
      ],
    });
    render(
      <AbilityMenuDialog
        group={group}
        cardName="Synthetic Barrier"
        legalActions={[
          { kind: 'special', groupId: 10, action: { kind: 'useAbility', abilityIndex: 0 } },
        ]}
        isPriority
        prioritySeat={0}
        onActivate={vi.fn()}
        onSpecial={onSpecial}
        onClose={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /ignore the static ability/ }));
    expect(onSpecial).toHaveBeenCalledWith(10, { kind: 'useAbility', abilityIndex: 0 });
  });

  it('offers to end the effect that made the permanent an Aura, with its cost', () => {
    const onSpecial = vi.fn();
    render(
      <AbilityMenuDialog
        group={sampleGroup({ abilities: [], endEffectCost: oneMana })}
        cardName="Synthetic Clinger"
        legalActions={[{ kind: 'special', groupId: 10, action: { kind: 'endEffect' } }]}
        isPriority
        prioritySeat={0}
        onActivate={vi.fn()}
        onSpecial={onSpecial}
        onClose={vi.fn()}
      />,
    );
    const entry = screen.getByRole('button', { name: /End the effect/ });
    expect(entry).toHaveTextContent('{1}');
    fireEvent.click(entry);
    expect(onSpecial).toHaveBeenCalledWith(10, { kind: 'endEffect' });
  });
});
