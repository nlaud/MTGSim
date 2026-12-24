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
  const onActivateAbility = vi.fn();
  const onNotice = vi.fn();
  render(
    <OutsideHandArea
      seat={0}
      abilityTexts={[
        { groupId: 4, abilityIndex: 1, text: '{1}, Exile this card: Gain 2 life. (Nice.)' },
      ]}
      onActivateAbility={onActivateAbility}
      cards={[{ group: flare, zone: 'graveyard' }]}
      cardCache={cardCache}
      decisionRequest={decisionRequest}
      canAct={canAct}
      onPlayLand={vi.fn()}
      onCastSpell={onCastSpell}
      onNotice={onNotice}
    />,
  );
  return { onCastSpell, onActivateAbility, onNotice };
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

  it('closes the zoom of a card that leaves by a click', () => {
    const onLeaveCard = vi.fn();
    render(
      <OutsideHandArea
        seat={0}
        cards={[
          {
            group: makeGroupView(4, {
              state: makeObjectViewState({ kind: { kind: 'card', value: 'test-flare-id' } }),
            }),
            zone: 'graveyard',
          },
        ]}
        cardCache={cardCache}
        decisionRequest={priority({ actions: [{ kind: 'castSpell', groupId: 4 }] })}
        canAct
        onPlayLand={vi.fn()}
        onCastSpell={vi.fn()}
        onLeaveCard={onLeaveCard}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /Test Flare/ }));
    expect(onLeaveCard).toHaveBeenCalled();
  });

  it('says why a card cannot be cast now', () => {
    const { onCastSpell, onNotice } = renderArea(
      priority({ blocked: [{ groupId: 4, reason: 'notEnoughMana' }] }),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Test Flare, in Graveyard' }));
    expect(onCastSpell).not.toHaveBeenCalled();
    expect(onNotice).toHaveBeenLastCalledWith('Not enough mana');
  });

  it('says that the seat does not have priority', () => {
    const { onNotice } = renderArea(null, false);
    fireEvent.click(screen.getByRole('button', { name: 'Test Flare, in Graveyard' }));
    expect(onNotice).toHaveBeenLastCalledWith('You do not have priority');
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

  const activate = (abilityIndex: number) =>
    ({
      kind: 'activateAbility',
      groupId: 4,
      abilityIndex,
      qty: '1',
      isManaAbility: false,
    }) as const;

  it('activates the only ability of a card in the graveyard with a click on the card', () => {
    const { onActivateAbility } = renderArea(priority({ actions: [activate(1)] }));
    const card = screen.getByRole('button', {
      name: 'Test Flare, in Graveyard (click to activate its ability)',
    });
    expect(card).toHaveClass('castable');
    expect(card.querySelector('button')).toBeNull();
    fireEvent.click(card);
    expect(onActivateAbility).toHaveBeenCalledWith(4, 1);
  });

  it('asks what to do with a card that can be cast and activated', () => {
    const { onCastSpell, onActivateAbility } = renderArea(
      priority({ actions: [{ kind: 'castSpell', groupId: 4 }, activate(1)] }),
    );
    const card = screen.getByRole('button', { name: /click to choose an action/ });
    fireEvent.click(card);
    expect(onCastSpell).not.toHaveBeenCalled();
    const dialog = screen.getByRole('dialog', { name: 'Test Flare' });
    expect(dialog).toHaveTextContent('Cast Test Flare.');
    expect(dialog).toHaveTextContent('{1}, Exile this card');
    fireEvent.click(screen.getByText('Gain 2 life.'));
    expect(onActivateAbility).toHaveBeenCalledWith(4, 1);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('activates a card dragged out of the second hand, and not one let go of inside it', () => {
    const { onActivateAbility } = renderArea(priority({ actions: [activate(0)] }));
    const card = screen.getByRole('button', { name: /click to activate/ });
    const drag = (toY: number) => {
      fireEvent.pointerDown(card, { button: 0, clientX: 50, clientY: 50 });
      fireEvent.pointerMove(window, { clientX: 60, clientY: toY });
      expect(card).toHaveClass('dragging');
      fireEvent.pointerUp(window, { clientX: 60, clientY: toY });
      fireEvent.click(toY < 0 ? document.body : card);
    };
    drag(20);
    expect(onActivateAbility).not.toHaveBeenCalled();
    drag(-100);
    expect(onActivateAbility).toHaveBeenCalledExactlyOnceWith(4, 0);
    expect(document.querySelector('.hand-drag-ghost')).toBeNull();
  });
});
