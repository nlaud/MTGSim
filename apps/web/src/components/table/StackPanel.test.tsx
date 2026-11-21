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
          abilities: [],
          manaCost: null,
          source: null,
        },
      },
      isCopy: false,
      owner: controller,
      controller,
      tapped: false,
      faceDown: false,
      summoningSick: false,
      counters: {},
      markedDamage: 0,
      deathtouchDamage: false,
      appliedEffects: [],
      timestamp: 0n,
      targets: [],
      attacking: null,
      blocking: null,
      attachedTo: null,
      protector: null,
      isCopy: false,
      activationsThisTurn: {},
      loyaltyActivatedThisTurn: false,
      triggersThisTurn: {},
      chosenModes: [],
      xValue: null,
      castWithFlashback: false,
      kickerPaid: false,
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

  it('draws an arrow from a counterspell to the spell it targets', () => {
    // jsdom has no ResizeObserver.
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
        unobserve = vi.fn();
      },
    );
    const bolt = spell(1, 'Bolt', 0);
    const counter = spell(2, 'Counter', 1);
    counter.state.targets = [{ kind: 'object', value: 1 }];
    const { container } = render(
      <StackPanel stack={[counter, bolt]} cardCache={{}} playerNames={['Seat 1', 'Seat 2']} />,
    );
    expect(container.querySelectorAll('.stack-link')).toHaveLength(1);
    expect(container.querySelector('[data-stack-group-id="2"]')).toHaveAttribute(
      'title',
      'Targets Bolt',
    );
  });

  it('draws no arrows when nothing on the stack targets another entry', () => {
    const { container } = render(
      <StackPanel stack={[spell(1, 'Bolt', 0)]} cardCache={{}} playerNames={['Seat 1']} />,
    );
    expect(container.querySelector('.stack-links')).toBeNull();
  });
});
