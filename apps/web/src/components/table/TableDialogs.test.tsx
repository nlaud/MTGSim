import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { parseCount } from '../cardStackUtils';
import { ColorChoiceDialog } from './ColorChoiceDialog';
import { PileQuantityDialog } from './PileQuantityDialog';
import { BlockAssignDialog } from './BlockAssignDialog';
import { DamageAssignDialog } from './DamageAssignDialog';
import type { DamageChoice } from '../../generated/DamageChoice';

describe('parseCount', () => {
  it('reads digit grouping and rejects anything that is not a whole number', () => {
    expect(parseCount('12,345,678,901,234,567,890')).toBe(12345678901234567890n);
    expect(parseCount(' 7 ')).toBe(7n);
    expect(parseCount('-1')).toBeNull();
    expect(parseCount('1.5')).toBeNull();
    expect(parseCount('')).toBeNull();
  });
});

describe('ColorChoiceDialog', () => {
  it('adds all the mana in the color the player clicks when it must be one color', () => {
    const onConfirm = vi.fn();
    render(
      <ColorChoiceDialog
        options={['black', 'green']}
        amount="3"
        mode="same"
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByText('Add 3 mana of one color.')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /Green/ }));
    expect(onConfirm).toHaveBeenCalledWith([['green', '3']]);
  });

  it('splits a huge amount between colors exactly', () => {
    const onConfirm = vi.fn();
    render(
      <ColorChoiceDialog
        options={['black', 'green']}
        amount="10000000000000000000"
        mode="anyCombination"
        onConfirm={onConfirm}
      />,
    );
    const add = screen.getByRole('button', { name: 'Add mana' });
    expect(add).toBeDisabled();
    fireEvent.change(screen.getByLabelText('Black'), { target: { value: '1,500' } });
    expect(screen.getByText('9,999,999,999,999,998,500 left')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Rest as Green' }));
    expect(add).toBeEnabled();
    fireEvent.click(add);
    expect(onConfirm).toHaveBeenCalledWith([
      ['black', '1500'],
      ['green', '9999999999999998500'],
    ]);
  });

  it('says how many are too many', () => {
    render(
      <ColorChoiceDialog
        options={['red', 'green']}
        amount="2"
        mode="anyCombination"
        onConfirm={vi.fn()}
      />,
    );
    fireEvent.change(screen.getByLabelText('Red'), { target: { value: '5' } });
    expect(screen.getByText('3 too many')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Add mana' })).toBeDisabled();
  });
});

describe('PileQuantityDialog', () => {
  it('starts with the whole pile and attacks with the number typed', () => {
    const onConfirm = vi.fn();
    render(
      <PileQuantityDialog
        verb="Attack"
        groupName="Elephant token"
        maxQty="5000"
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );
    const field = screen.getByLabelText('How many Elephant token');
    expect(field).toHaveValue('5,000');
    fireEvent.change(field, { target: { value: '2000' } });
    fireEvent.click(screen.getByRole('button', { name: 'Attack with 2,000' }));
    expect(onConfirm).toHaveBeenCalledWith('2000', { kind: 'player', value: 0 });
  });

  it('refuses a number above the pile size and cancels on Escape', () => {
    const onCancel = vi.fn();
    render(
      <PileQuantityDialog
        verb="Block"
        groupName="Elephant token"
        objectName="Goblin"
        maxQty="3"
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />,
    );
    expect(screen.getByRole('dialog', { name: 'Block Goblin' })).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('How many Elephant token'), {
      target: { value: '4' },
    });
    expect(screen.getByText('Enter a whole number from 1 to 3.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Block' })).toBeDisabled();
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe('BlockAssignDialog', () => {
  it('puts the number of blockers asked for on each blocked attacker of a pile', () => {
    const onConfirm = vi.fn();
    render(
      <BlockAssignDialog
        blockerName="Squire"
        attackerName="Ogre"
        freeBlockers="4"
        attackers="3"
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );
    expect(screen.getByLabelText('How many Ogre to block')).toHaveValue('3');
    expect(screen.getByLabelText('Squire on each Ogre')).toHaveValue('1');
    expect(screen.getByRole('status')).toHaveTextContent('Uses 3 of 4 Squire on 3 of 3 Ogre.');
    fireEvent.change(screen.getByLabelText('Squire on each Ogre'), { target: { value: '2' } });
    expect(screen.getByRole('status')).toHaveTextContent('That needs 6 Squire, and 4 are free.');
    expect(screen.getByRole('button', { name: 'Block' })).toBeDisabled();
    fireEvent.change(screen.getByLabelText('How many Ogre to block'), { target: { value: '2' } });
    fireEvent.click(screen.getByRole('button', { name: 'Block with 4' }));
    expect(onConfirm).toHaveBeenCalledWith([{ blockers: '4', attackers: '2' }]);
  });

  it('asks only for the blocker count against a single attacker, starting with all of them', () => {
    const onConfirm = vi.fn();
    render(
      <BlockAssignDialog
        blockerName="Squire"
        attackerName="Ogre"
        freeBlockers="3"
        attackers="1"
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );
    expect(screen.queryByLabelText('How many Ogre to block')).toBeNull();
    expect(screen.getByLabelText('How many Squire')).toHaveValue('3');
    fireEvent.click(screen.getByRole('button', { name: 'Block with 3' }));
    expect(onConfirm).toHaveBeenCalledWith([{ blockers: '3', attackers: '1' }]);
  });

  it('splits the blockers over the attackers in groups, from all on one to one on each', () => {
    const onConfirm = vi.fn();
    render(
      <BlockAssignDialog
        blockerName="Squire"
        attackerName="Ogre"
        freeBlockers="4"
        attackers="3"
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'All on one' }));
    expect(screen.getByLabelText('How many Ogre to block')).toHaveValue('1');
    expect(screen.getByLabelText('Squire on each Ogre')).toHaveValue('4');
    expect(screen.getByRole('status')).toHaveTextContent('Uses 4 of 4 Squire on 1 of 3 Ogre.');
    fireEvent.change(screen.getByLabelText('Squire on each Ogre'), { target: { value: '3' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add a group' }));
    expect(screen.getByLabelText('How many Ogre to block, group 2')).toHaveValue('1');
    expect(screen.getByLabelText('Squire on each Ogre, group 2')).toHaveValue('1');
    fireEvent.change(screen.getByLabelText('How many Ogre to block, group 2'), {
      target: { value: '3' },
    });
    expect(screen.getByRole('status')).toHaveTextContent(
      'That blocks 4 Ogre, and 3 can be blocked.',
    );
    fireEvent.change(screen.getByLabelText('How many Ogre to block, group 2'), {
      target: { value: '1' },
    });
    expect(screen.getByRole('button', { name: 'Add a group' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'Block with 4' }));
    expect(onConfirm).toHaveBeenCalledWith([
      { blockers: '3', attackers: '1' },
      { blockers: '1', attackers: '1' },
    ]);
  });

  it('asks only for blockers on each attacker when joining a block on several attackers', () => {
    const onConfirm = vi.fn();
    render(
      <BlockAssignDialog
        blockerName="Knight"
        attackerName="Ogre"
        freeBlockers="5"
        attackers="2"
        joining
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );
    expect(screen.queryByLabelText('How many Ogre to block')).toBeNull();
    expect(screen.getByLabelText('Knight on each Ogre')).toHaveValue('2');
    expect(screen.getByRole('status')).toHaveTextContent(
      'Uses 4 of 5 Knight on the 2 Ogre already blocked.',
    );
    fireEvent.click(screen.getByRole('button', { name: 'Block with 4' }));
    expect(onConfirm).toHaveBeenCalledWith([{ blockers: '4', attackers: '2' }]);
  });
});

describe('DamageAssignDialog', () => {
  const choice: DamageChoice = {
    attacker: 1,
    attackers: '1',
    power: 5,
    trample: true,
    deathtouch: false,
    defenderSeat: 1,
    blocking: false,
    blockers: [
      { blocker: 2, copies: '2', lethal: 1 },
      { blocker: 3, copies: '1', lethal: 3 },
    ],
    suggested: {
      attacker: 1,
      blockers: [
        { blocker: 2, split: [{ copies: '2', each: 1 }] },
        { blocker: 3, split: [{ copies: '1', each: 3 }] },
      ],
      player: 0,
    },
  };
  const names: Record<number, string> = { 1: 'Rhino', 2: 'Sapling', 3: 'Wall' };
  const renderDialog = (onConfirm = vi.fn()) => {
    render(
      <DamageAssignDialog
        choices={[choice]}
        nameOf={(id) => names[id] ?? ''}
        playerName={() => 'Seat 2'}
        onConfirm={onConfirm}
      />,
    );
    return onConfirm;
  };

  it('says what a blocking creature divides its damage among', () => {
    render(
      <DamageAssignDialog
        choices={[{ ...choice, trample: false, blocking: true }]}
        nameOf={(id) => names[id] ?? ''}
        playerName={() => 'Seat 2'}
        onConfirm={vi.fn()}
      />,
    );
    expect(
      screen.getByText("Divide each blocker's damage among the creatures it blocks."),
    ).toBeVisible();
    fireEvent.change(screen.getByLabelText('How many Sapling'), { target: { value: '1' } });
    expect(screen.getByRole('status')).toHaveTextContent(
      'The groups of each attacker must add up to the creatures each Rhino blocks.',
    );
  });

  it('starts from the suggestion and keeps the rules of trample', () => {
    const onConfirm = renderDialog();
    expect(screen.getByRole('status')).toHaveTextContent('All damage is assigned.');
    fireEvent.change(screen.getByLabelText('Damage to Wall'), { target: { value: '1' } });
    fireEvent.change(screen.getByLabelText('Damage to Seat 2'), { target: { value: '2' } });
    expect(screen.getByRole('status')).toHaveTextContent(
      'Each blocker needs lethal damage before the rest tramples over.',
    );
    expect(screen.getByRole('button', { name: 'Assign damage' })).toBeDisabled();
    fireEvent.change(screen.getByLabelText('Damage to Seat 2'), { target: { value: '0' } });
    expect(screen.getByRole('status')).toHaveTextContent('Rhino has 2 damage left to assign.');
    fireEvent.click(screen.getByRole('button', { name: 'Suggested' }));
    expect(screen.getByLabelText('Damage to Wall')).toHaveValue('3');
    fireEvent.click(screen.getByRole('button', { name: 'Assign damage' }));
    expect(onConfirm).toHaveBeenCalledWith([choice.suggested]);
  });

  it('gives the copies of one blocking pile different damage', () => {
    const onConfirm = renderDialog();
    fireEvent.click(screen.getByRole('button', { name: 'Split Sapling further' }));
    fireEvent.change(screen.getByLabelText('How many Sapling, group 1'), {
      target: { value: '1' },
    });
    fireEvent.change(screen.getByLabelText('Damage to each Sapling, group 1'), {
      target: { value: '2' },
    });
    expect(screen.getByLabelText('How many Sapling, group 2')).toHaveValue('1');
    fireEvent.click(screen.getByRole('button', { name: 'Assign damage' }));
    expect(onConfirm).toHaveBeenCalledWith([
      {
        attacker: 1,
        blockers: [
          {
            blocker: 2,
            split: [
              { copies: '1', each: 2 },
              { copies: '1', each: 0 },
            ],
          },
          { blocker: 3, split: [{ copies: '1', each: 3 }] },
        ],
        player: 0,
      },
    ]);
  });
});
