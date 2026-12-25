import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import { BattlefieldTile } from './BattlefieldTile';
import { PileQuantityDialog } from './PileQuantityDialog';
import { castNotes } from './castNotes';
import { makeCardDetail, makeGroupView, makeObjectViewState, permanent } from './testGroups';

const cache: Record<string, CardDetail> = {
  host: makeCardDetail('Test Squire', { typeLine: 'Creature - Human' }),
  aura: makeCardDetail('Test Rampart', { typeLine: 'Enchantment - Aura' }),
  blade: makeCardDetail('Test Blade', { typeLine: 'Artifact - Equipment' }),
  saga: makeCardDetail('Test Chronicle', { typeLine: 'Enchantment - Saga' }),
  battle: makeCardDetail('Test Bastion', { typeLine: 'Battle - Siege' }),
};

describe('BattlefieldTile attachments', () => {
  const host = permanent(1, 'host');
  const aura = permanent(2, 'aura', { attachedTo: 1 });
  const blades = permanent(3, 'blade', { attachedTo: 1 }, '3');

  it('tucks each attachment under its host with a count for a pile', () => {
    render(
      <BattlefieldTile
        group={host}
        cardCache={cache}
        isSandbox={false}
        attachments={[aura, blades]}
      />,
    );
    const tile = screen.getAllByText('Test Squire')[0]?.closest('.bf-tile');
    expect(tile).toHaveClass('has-attachments');
    expect(tile).toHaveAttribute('data-attachments', '2');
    expect(
      screen.getByRole('button', { name: '1 Test Rampart, attached to Test Squire' }),
    ).toBeInTheDocument();
    const pile = screen.getByRole('button', { name: '3 Test Blade, attached to Test Squire' });
    expect(pile).toHaveTextContent('x3');
  });

  it('opens an attachment on its own, not the host', () => {
    const onTileClick = vi.fn();
    render(
      <BattlefieldTile
        group={host}
        cardCache={cache}
        isSandbox={false}
        attachments={[aura]}
        onTileClick={onTileClick}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /Test Rampart, attached/ }));
    expect(onTileClick).toHaveBeenCalledTimes(1);
    expect(onTileClick).toHaveBeenCalledWith(aura);
  });

  it('marks an attachment that the spell being cast can target', () => {
    render(
      <BattlefieldTile
        group={host}
        cardCache={cache}
        isSandbox={false}
        attachments={[aura]}
        legalTargetIds={[2]}
      />,
    );
    expect(screen.getByRole('button', { name: /Test Rampart, attached/ })).toHaveClass(
      'target-legal',
    );
  });

  it('draws a tile with no attachments plain', () => {
    render(<BattlefieldTile group={host} cardCache={cache} isSandbox={false} />);
    const tile = screen.getAllByText('Test Squire')[0]?.closest('.bf-tile');
    expect(tile).not.toHaveClass('has-attachments');
    expect(tile).not.toHaveAttribute('data-attachments');
  });
});

describe('BattlefieldTile zoom', () => {
  it('shows the new notes when the permanent changes under the pointer', () => {
    const onHoverCard = vi.fn();
    const tile = (markedDamage: number) => (
      <BattlefieldTile
        group={permanent(1, 'host', { markedDamage })}
        cardCache={cache}
        isSandbox={false}
        onHoverCard={onHoverCard}
      />
    );
    const { container, rerender } = render(tile(2));
    fireEvent.mouseEnter(container.querySelector('.bf-tile') ?? container);
    expect(onHoverCard.mock.lastCall?.[2]).toEqual(['2 damage marked']);
    rerender(tile(0));
    expect(onHoverCard).toHaveBeenCalledTimes(2);
    expect(onHoverCard.mock.lastCall?.[2]).toEqual([]);
  });
});

describe('BattlefieldTile badges', () => {
  it('shows defense and the protector on a battle', () => {
    render(
      <BattlefieldTile
        group={permanent(5, 'battle', { counters: { defense: '4' }, protector: 1 })}
        cardCache={cache}
        isSandbox={false}
      />,
    );
    expect(screen.getByTitle('Defense: 4')).toHaveTextContent('Defense 4');
    expect(screen.getByTitle('Protected by Seat 2')).toHaveTextContent('Prot Seat 2');
  });

  it('shows the lore of a Saga', () => {
    render(
      <BattlefieldTile
        group={permanent(6, 'saga', { counters: { lore: '2' } })}
        cardCache={cache}
        isSandbox={false}
      />,
    );
    expect(screen.getByTitle('Lore counters: 2')).toBeInTheDocument();
  });

  it('shows that a permanent is owned by another player', () => {
    render(
      <BattlefieldTile
        group={permanent(7, 'host', { owner: 0, controller: 1 })}
        cardCache={cache}
        isSandbox={false}
      />,
    );
    expect(screen.getByTitle('Seat 2 controls this. Seat 1 owns it.')).toHaveTextContent('Of S1');
  });

  it('marks a planeswalker or battle that can be attacked', () => {
    render(
      <BattlefieldTile
        group={permanent(5, 'battle', { counters: { defense: '4' } })}
        cardCache={cache}
        isSandbox={false}
        isAttackTarget
      />,
    );
    expect(screen.getByRole('button', { name: /^1 Test Bastion/ })).toHaveClass('attack-target');
  });
});

describe('attack target names', () => {
  it('names the planeswalker or battle an attacking pile can attack', () => {
    render(
      <PileQuantityDialog
        verb="Attack"
        groupName="Test Squire"
        maxQty="4"
        defenders={[
          { kind: 'player', value: 1 },
          { kind: 'planeswalker', value: 7 },
          { kind: 'battle', value: 8 },
        ]}
        playerNames={['Seat 1', 'Seat 2']}
        defenderName={(id) => (id === 7 ? 'Test Sage' : 'Test Bastion')}
        onConfirm={vi.fn()}
        onCancel={vi.fn()}
      />,
    );
    const options = screen.getAllByRole('option').map((o) => o.textContent);
    expect(options).toEqual(['Seat 2', 'Test Sage (planeswalker)', 'Test Bastion (battle)']);
  });
});

describe('castNotes', () => {
  it('lists what was chosen as the spell was cast', () => {
    const spell = permanent(1, 'host', {
      xValue: '12000000000000',
      chosenModes: [0, 2],
      optionalCostsPaid: [{ keyword: 'kicker', cost: [], times: 1 }],
      isFused: true,
      castFor: 'flashback',
    });
    expect(castNotes(spell)).toEqual([
      'X = 12,000,000,000,000',
      'Modes 1, 3',
      'Kicked',
      'Fused',
      'Flashback',
    ]);
    expect(castNotes(permanent(1, 'host'))).toEqual([]);
  });

  it('names the opponent who gets the gift of a spell', () => {
    const optionalCostsPaid = [{ keyword: 'gift' as const, cost: [], times: 1 }];
    const state = makeObjectViewState({ optionalCostsPaid, chosenText: 'Seat 3' });
    expect(castNotes(makeGroupView(1, { state }))).toEqual(['Gift for Seat 3']);
    expect(castNotes(permanent(1, 'host', { optionalCostsPaid }))).toEqual(['Gift promised']);
  });
});

describe('BattlefieldTile activatable glow', () => {
  it('glows when an ability can be activated now', () => {
    render(
      <BattlefieldTile
        group={permanent(1, 'host')}
        cardCache={cache}
        isSandbox={false}
        canActivate
      />,
    );
    expect(screen.getAllByText('Test Squire')[0]?.closest('.bf-tile')).toHaveClass('can-activate');
  });

  it('glows on an attachment whose ability can be activated now', () => {
    const aura = makeGroupView(2, {
      state: makeObjectViewState({ kind: { kind: 'card', value: 'aura' }, attachedTo: 1 }),
    });
    render(
      <BattlefieldTile
        group={permanent(1, 'host')}
        cardCache={cache}
        isSandbox={false}
        attachments={[aura]}
        activatableIds={[2]}
      />,
    );
    expect(screen.getByRole('button', { name: /attached to Test Squire/ })).toHaveClass(
      'can-activate',
    );
  });

  it('does not glow without an activatable ability', () => {
    render(<BattlefieldTile group={permanent(1, 'host')} cardCache={cache} isSandbox={false} />);
    expect(screen.getAllByText('Test Squire')[0]?.closest('.bf-tile')).not.toHaveClass(
      'can-activate',
    );
  });
});

describe('BattlefieldTile merged permanents', () => {
  const merged = makeGroupView(5, {
    state: makeObjectViewState({
      kind: { kind: 'card', value: 'host' },
      merged: [{ kind: 'card', value: 'aura' }],
    }),
  });

  it('shows the cards under the top card as strips and a badge', () => {
    render(<BattlefieldTile group={merged} cardCache={cache} isSandbox={false} />);
    const tile = screen.getAllByText('Test Squire')[0]?.closest('.bf-tile');
    expect(tile).toHaveClass('merged');
    expect(tile).toHaveAttribute('data-merged', '2');
    expect(screen.getByLabelText('Test Rampart, merged into this permanent')).toBeInTheDocument();
    expect(screen.getByText('Merged 2')).toBeInTheDocument();
  });
});

describe('BattlefieldTile chosen colors', () => {
  const withColors = (chosenColors: ('white' | 'black' | 'blue')[]) =>
    makeGroupView(6, {
      state: makeObjectViewState({ kind: { kind: 'card', value: 'host' }, chosenColors }),
    });

  it('shows a mana symbol for each chosen color and names them in a tooltip', () => {
    const { container } = render(
      <BattlefieldTile
        group={withColors(['white', 'black'])}
        cardCache={cache}
        isSandbox={false}
      />,
    );
    const colors = screen.getByRole('img', { name: 'Chosen colors: White and Black' });
    expect(colors).toHaveAttribute('title', 'Chosen colors: White and Black');
    expect(
      [...container.querySelectorAll('.chosen-colors .mana-pip')].map((p) => p.textContent),
    ).toEqual(['W', 'B']);
  });

  it('names a single chosen color in the singular', () => {
    render(<BattlefieldTile group={withColors(['blue'])} cardCache={cache} isSandbox={false} />);
    expect(screen.getByRole('img', { name: 'Chosen color: Blue' })).toBeInTheDocument();
  });

  it('shows no symbols for a permanent that chose nothing', () => {
    const { container } = render(
      <BattlefieldTile group={withColors([])} cardCache={cache} isSandbox={false} />,
    );
    expect(container.querySelector('.chosen-colors')).toBeNull();
  });
});
