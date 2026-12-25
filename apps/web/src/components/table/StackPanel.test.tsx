import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { Group } from '../../generated/Group';
import { StackPanel } from './StackPanel';
import { makeCardDetail, makeObjectState, permanent } from './testGroups';

function spell(id: number, name: string, controller: number): Group {
  return {
    id,
    qty: '1',
    pinned: false,
    state: makeObjectState({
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
      owner: controller,
      controller,
    }),
  };
}

function firstEntry(container: HTMLElement): HTMLElement {
  const entry = container.querySelector<HTMLElement>('.stk');
  if (!entry) throw new Error('The stack shows no entry');
  return entry;
}

describe('StackPanel', () => {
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

  it('shows an ability with its text and the name and art of its permanent, a copy included', () => {
    const copy = permanent(7, 'clone', {
      artSource: { kind: 'card', value: { oracleId: 'bear', face: 0 } },
    });
    const ability: Group = {
      id: 9,
      qty: '1',
      pinned: false,
      state: makeObjectState({
        kind: {
          kind: 'ability',
          value: {
            sourceGroupId: 7,
            sourceCardId: 'clone',
            sourceSnapshot: null,
            abilityIndex: 0,
            ability: null,
            kind: 'activated',
            controller: 0,
            targets: [],
            chosenModes: [],
            xValue: null,
            effects: [],
            triggerContext: null,
          },
        },
      }),
    };
    const cache = {
      clone: makeCardDetail('Test Clone'),
      bear: makeCardDetail('Test Bear'),
    };
    const { container } = render(
      <StackPanel
        stack={[ability]}
        texts={[{ groupId: 9, sourceName: 'Test Clone', text: '{T}: ~ does a thing.' }]}
        battlefield={[copy]}
        cardCache={cache}
        playerNames={['A', 'B']}
      />,
    );
    const img = container.querySelector('img');
    expect(img?.getAttribute('src')).toContain('/api/images/test-bear-printing-id/0/art');
    expect(container.querySelector('.stk b')).toHaveTextContent('Test Bear');
    expect(container.querySelector('.stk-effect')).toHaveTextContent(
      '{T}: Test Bear does a thing.',
    );
  });

  it('shows no art in front of an ability that a rule creates', () => {
    const ability: Group = {
      id: 4,
      qty: '1',
      pinned: false,
      state: makeObjectState({
        kind: {
          kind: 'ability',
          value: {
            sourceGroupId: 999,
            sourceCardId: null,
            sourceSnapshot: null,
            abilityIndex: 0,
            ability: null,
            kind: 'triggered',
            controller: 0,
            targets: [],
            chosenModes: [],
            xValue: null,
            effects: [],
            triggerContext: null,
          },
        },
      }),
    };
    const { container } = render(
      <StackPanel
        stack={[ability]}
        texts={[
          {
            groupId: 4,
            sourceName: 'The monarch',
            text: 'The monarch draws a card as their end step begins.',
          },
        ]}
        cardCache={{}}
        playerNames={['A', 'B']}
      />,
    );
    const entry = container.querySelector('.stk');
    expect(entry).toHaveClass('stk-no-art');
    expect(entry?.querySelector('img, .stk-ph')).toBeNull();
    expect(entry?.querySelector('b')).toHaveTextContent('The monarch');
  });

  it('puts the picture of a card that left next to its delayed trigger', () => {
    const ability: Group = {
      id: 4,
      qty: '1',
      pinned: false,
      state: makeObjectState({
        artSource: { kind: 'card', value: { oracleId: 'chant', face: 0 } },
        kind: {
          kind: 'ability',
          value: {
            sourceGroupId: 999,
            sourceCardId: null,
            sourceSnapshot: null,
            abilityIndex: 0,
            ability: null,
            kind: 'triggered',
            controller: 0,
            targets: [],
            chosenModes: [],
            xValue: null,
            effects: [],
            triggerContext: null,
          },
        },
      }),
    };
    const { container } = render(
      <StackPanel
        stack={[ability]}
        texts={[
          {
            groupId: 4,
            sourceName: 'Test Chant',
            text: 'Test Chant is cast again.',
          },
        ]}
        cardCache={{ chant: makeCardDetail('Test Chant') }}
        playerNames={['A', 'B']}
      />,
    );
    const entry = container.querySelector('.stk');
    expect(entry).not.toHaveClass('stk-no-art');
    expect(entry?.querySelector('img')).not.toBeNull();
  });

  it('shows the card of a spell when its entry is hovered, and hides it when the pointer leaves', () => {
    const onHoverCard = vi.fn();
    const onLeaveCard = vi.fn();
    const bolt: Group = {
      id: 3,
      qty: '1',
      pinned: false,
      state: makeObjectState({ kind: { kind: 'card', value: 'bolt' }, owner: 0, controller: 0 }),
    };
    const { container } = render(
      <StackPanel
        stack={[bolt]}
        cardCache={{ bolt: makeCardDetail('Test Bolt') }}
        playerNames={['A', 'B']}
        onHoverCard={onHoverCard}
        onLeaveCard={onLeaveCard}
      />,
    );
    const entry = firstEntry(container);
    fireEvent.mouseEnter(entry);
    expect(onHoverCard).toHaveBeenCalledTimes(1);
    expect((onHoverCard.mock.calls[0] as [string[]])[0]).toEqual([
      '/api/images/test-bolt-printing-id/0/display?v=2',
    ]);
    fireEvent.mouseLeave(entry);
    expect(onLeaveCard).toHaveBeenCalledTimes(1);
  });

  it('shows the source card of an ability when its entry is hovered', () => {
    const onHoverCard = vi.fn();
    const ability: Group = {
      id: 9,
      qty: '1',
      pinned: false,
      state: makeObjectState({
        kind: {
          kind: 'ability',
          value: {
            sourceGroupId: 7,
            sourceCardId: 'engine',
            sourceSnapshot: null,
            abilityIndex: 0,
            ability: null,
            kind: 'triggered',
            controller: 0,
            targets: [],
            chosenModes: [],
            xValue: null,
            effects: [],
            triggerContext: null,
          },
        },
      }),
    };
    const { container } = render(
      <StackPanel
        stack={[ability]}
        cardCache={{ engine: makeCardDetail('Test Engine') }}
        playerNames={['A', 'B']}
        onHoverCard={onHoverCard}
      />,
    );
    fireEvent.mouseEnter(firstEntry(container));
    expect((onHoverCard.mock.calls[0] as [string[]])[0]).toEqual([
      '/api/images/test-engine-printing-id/0/display?v=2',
    ]);
  });

  it('hides the card when the hovered entry leaves the stack', () => {
    const onLeaveCard = vi.fn();
    const props = { cardCache: {}, playerNames: ['A', 'B'], onLeaveCard };
    const { container, rerender } = render(<StackPanel stack={stack} {...props} />);
    fireEvent.mouseEnter(firstEntry(container));
    rerender(<StackPanel stack={stack.slice(1)} {...props} />);
    expect(onLeaveCard).toHaveBeenCalled();
  });
});
