import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import { OutsideHandArea } from './OutsideHandArea';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';

const cardCache: Record<string, CardDetail> = {
  'test-flare-id': makeCardDetail('Test Flare', { oracleId: 'test-flare-id' }),
};

const flare = makeGroupView(4, {
  state: makeObjectViewState({ kind: { kind: 'card', value: 'test-flare-id' } }),
});

function priority(overrides: Partial<Extract<DecisionRequest, { kind: 'priority' }>> = {}) {
  return { kind: 'priority', seat: 0, actions: [], blocked: [], ...overrides } as DecisionRequest;
}

function renderArea(decisionRequest: DecisionRequest | null, canAct = true) {
  const onCastSpell = vi.fn();
  render(
    <OutsideHandArea
      seat={0}
      cards={[{ group: flare, zone: 'graveyard' }]}
      cardCache={cardCache}
      decisionRequest={decisionRequest}
      canAct={canAct}
      onPlayLand={vi.fn()}
      onCastSpell={onCastSpell}
    />,
  );
  return { onCastSpell };
}

describe('OutsideHandArea', () => {
  it('shows nothing when no card outside the hand can be cast', () => {
    const { container } = render(
      <OutsideHandArea
        seat={0}
        cards={[]}
        cardCache={cardCache}
        decisionRequest={null}
        canAct
        onPlayLand={vi.fn()}
        onCastSpell={vi.fn()}
      />,
    );
    expect(container).toBeEmptyDOMElement();
  });

  it('casts a card the seat can cast now, and names its zone', () => {
    const { onCastSpell } = renderArea(priority({ actions: [{ kind: 'castSpell', groupId: 4 }] }));
    const card = screen.getByRole('button', {
      name: 'Test Flare, in Graveyard (click to cast spell)',
    });
    expect(card).toHaveClass('castable');
    expect(card).toHaveTextContent('Graveyard');
    fireEvent.click(card);
    expect(onCastSpell).toHaveBeenCalledWith(4);
  });

  it('shows a face-down exiled card to the player who may look at it, and casts it', () => {
    const onCastSpell = vi.fn();
    const hidden = makeGroupView(7, {
      state: makeObjectViewState({
        faceDown: true,
        kind: { kind: 'card', value: 'test-flare-id' },
      }),
    });
    render(
      <OutsideHandArea
        seat={0}
        cards={[{ group: hidden, zone: 'exile' }]}
        cardCache={cardCache}
        decisionRequest={priority({ actions: [{ kind: 'castSpell', groupId: 7 }] })}
        canAct
        onPlayLand={vi.fn()}
        onCastSpell={onCastSpell}
      />,
    );
    const card = screen.getByRole('button', {
      name: 'Test Flare, in Exile (click to cast spell)',
    });
    expect(card).toHaveClass('castable');
    fireEvent.click(card);
    expect(onCastSpell).toHaveBeenCalledWith(7);
  });

  it('says why a card cannot be cast now', () => {
    const { onCastSpell } = renderArea(
      priority({ blocked: [{ groupId: 4, reason: 'notEnoughMana' }] }),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Test Flare, in Graveyard' }));
    expect(onCastSpell).not.toHaveBeenCalled();
    expect(screen.getByRole('status')).toHaveTextContent('Not enough mana');
  });

  it('says that the seat does not have priority', () => {
    renderArea(null, false);
    fireEvent.click(screen.getByRole('button', { name: 'Test Flare, in Graveyard' }));
    expect(screen.getByRole('status')).toHaveTextContent('You do not have priority');
  });

  it('allows taking a companion into hand and displays commander tax', () => {
    const onTakeCompanion = vi.fn();
    const cmdGroup = makeGroupView(5, {
      state: makeObjectViewState({ commander: 0, kind: { kind: 'card', value: 'test-flare-id' } }),
    });
    const compGroup = makeGroupView(6, {
      state: makeObjectViewState({ kind: { kind: 'card', value: 'test-flare-id' } }),
    });

    render(
      <OutsideHandArea
        seat={0}
        cards={[
          { group: cmdGroup, zone: 'command' },
          { group: compGroup, zone: 'companion' },
        ]}
        cardCache={cardCache}
        decisionRequest={priority({
          actions: [{ kind: 'takeCompanion', groupId: 6 }],
        })}
        canAct={true}
        onPlayLand={vi.fn()}
        onCastSpell={vi.fn()}
        onTakeCompanion={onTakeCompanion}
        commanders={[
          {
            commander: 0,
            cardId: 'test-flare-id',
            owner: 0,
            tax: '2',
            castCount: 1,
            damageTaken: ['0', '0'],
          },
        ]}
      />,
    );

    const cmdCard = screen.getByRole('button', {
      name: /Test Flare, in Command, costs 2 more with commander tax/,
    });
    expect(cmdCard).toBeInTheDocument();
    expect(cmdCard).toHaveTextContent('+2');

    const compCard = screen.getByRole('button', {
      name: /Test Flare, in Companion \(click to pay 3 and put it into your hand\)/,
    });
    expect(compCard).toHaveClass('castable');
    fireEvent.click(compCard);
    expect(onTakeCompanion).toHaveBeenCalledWith(6);
  });

  it('shows an Activate button on a graveyard card with an ability that works from there', () => {
    const onActivateAbility = vi.fn();
    const onCastSpell = vi.fn();
    render(
      <OutsideHandArea
        seat={0}
        cards={[{ group: flare, zone: 'graveyard' }]}
        cardCache={cardCache}
        decisionRequest={priority({
          actions: [
            {
              kind: 'activateAbility',
              groupId: flare.id,
              abilityIndex: 1,
              qty: '1',
              isManaAbility: false,
            },
          ],
        })}
        canAct={true}
        onPlayLand={vi.fn()}
        onCastSpell={onCastSpell}
        onActivateAbility={onActivateAbility}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Activate ability of Test Flare' }));
    expect(onActivateAbility).toHaveBeenCalledWith(flare.id, 1);
    expect(onCastSpell).not.toHaveBeenCalled();
  });
});
