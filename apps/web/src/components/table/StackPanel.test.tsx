import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { Group } from '../../generated/Group';
import { StackPanel } from './StackPanel';

function spell(id: number, name: string, controller: number): Group {
  return {
    id,
    qty: '1',
    pinned: false,
    state: {
      kind: {
        kind: 'token',
        value: {
          name,
          cardTypes: ['instant'],
          supertypes: [],
          subtypes: [],
          colors: [],
          power: null,
          toughness: null,
          keywords: [],
          source: null,
        },
      },
      owner: controller,
      controller,
      tapped: false,
      faceDown: false,
      summoningSick: false,
      counters: {},
      markedDamage: 0,
      deathtouchDamage: false,
      powerModifier: 0,
      toughnessModifier: 0,
      grantedKeywords: [],
      targets: [],
      attacking: null,
      blocking: null,
    },
  };
}

describe('StackPanel', () => {
  // The game lists the stack top first: the counterspell, cast last, resolves next.
  const stack = [spell(2, 'Test Counter', 1), spell(1, 'Test Bear Spell', 0)];

  it('shows the top of the stack first', () => {
    render(<StackPanel stack={stack} cardCache={{}} playerNames={['Seat 1', 'Seat 2']} />);
    const names = screen.getAllByText(/^Test /).map((el) => el.textContent);
    expect(names).toEqual(['Test Counter', 'Test Bear Spell']);
  });

  it('lets a legal target on the stack be clicked', () => {
    const onTarget = vi.fn();
    render(
      <StackPanel
        stack={stack}
        cardCache={{}}
        playerNames={['Seat 1', 'Seat 2']}
        legalTargetIds={[1]}
        onTargetEntry={onTarget}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Target Test Bear Spell' }));
    expect(onTarget).toHaveBeenCalledWith(stack[1]);
    expect(screen.queryByRole('button', { name: 'Target Test Counter' })).toBeNull();
  });
});
