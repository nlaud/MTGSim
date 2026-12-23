import { act, fireEvent, render, screen } from '@testing-library/react';
import type { ComponentProps } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import { HandArea } from './HandArea';
import type { HandPick } from './HandArea';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';

const testForest = makeCardDetail('Test Forest', {
  oracleId: 'test-forest-id',
  typeLine: 'Land',
  defaultPrintingId: 'test-forest-printing',
});

const cardCache: Record<string, CardDetail> = { 'test-forest-id': testForest };

function forestGroup(id: number, qty: string): GroupView {
  return makeGroupView(id, {
    qty,
    state: makeObjectViewState({
      kind: { kind: 'card', value: 'test-forest-id' },
      cardTypes: ['land'],
    }),
  });
}

type Props = ComponentProps<typeof HandArea>;

function nth(elements: HTMLElement[], index: number): HTMLElement {
  const element = elements[index];
  if (!element) {
    throw new Error(`No element at index ${index.toString()}`);
  }
  return element;
}

function renderHand(overrides: Partial<Props>) {
  const props: Props = {
    hand: [],
    order: [],
    onReorder: vi.fn(),
    onCardsLeaving: vi.fn(),
    cardCache,
    decisionRequest: null,
    canAct: true,
    onPlayLand: vi.fn(),
    onCastSpell: vi.fn(),
    onConfirmBottom: vi.fn(),
    onConfirmDiscard: vi.fn(),
    onNotice: vi.fn(),
    ...overrides,
  };
  render(<HandArea {...props} />);
  return props;
}

describe('HandArea', () => {
  it('renders the empty hand placeholder', () => {
    renderHand({ canAct: false });
    expect(screen.getByText('Empty hand')).toBeInTheDocument();
  });

  it('shows every card on its own, with no stack and no count', () => {
    renderHand({ hand: [forestGroup(101, '3')], order: ['101:0', '101:1', '101:2'] });
    expect(screen.getAllByRole('button', { name: /Test Forest/ })).toHaveLength(3);
    expect(screen.getByLabelText('Test Forest, card 2 of 3')).toBeInTheDocument();
    expect(document.querySelector('.hand .count')).toBeNull();
  });

  it('plays the clicked land and reports that card as leaving', () => {
    const props = renderHand({
      hand: [forestGroup(101, '2')],
      order: ['101:0', '101:1'],
      decisionRequest: {
        kind: 'priority',
        seat: 0,
        actions: [{ kind: 'playLand', groupId: 101 }],
        blocked: [],
      },
    });
    const cards = screen.getAllByRole('button', { name: /Test Forest/ });
    expect(cards[1]).toHaveClass('playable');
    fireEvent.click(nth(cards, 1));
    expect(props.onCardsLeaving).toHaveBeenCalledWith(['101:1']);
    expect(props.onPlayLand).toHaveBeenCalledWith(101, '101:1');
  });

  it('asks what to do with a card that can also be discarded as a special action', () => {
    const props = renderHand({
      hand: [forestGroup(101, '1')],
      order: ['101:0'],
      onSpecialAction: vi.fn(),
      decisionRequest: {
        kind: 'priority',
        seat: 0,
        actions: [
          { kind: 'playLand', groupId: 101 },
          { kind: 'special', groupId: 101, action: { kind: 'useAbility', abilityIndex: 0 } },
        ],
        blocked: [],
      },
    });
    fireEvent.click(screen.getByRole('button', { name: /Test Forest/ }));
    expect(props.onPlayLand).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Play it' })).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: 'Discard it' }));
    expect(props.onSpecialAction).toHaveBeenCalledWith(101, {
      kind: 'useAbility',
      abilityIndex: 0,
    });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('says why a card that cannot be cast cannot, and sends nothing', () => {
    const props = renderHand({
      hand: [forestGroup(101, '1')],
      order: ['101:0'],
      decisionRequest: {
        kind: 'priority',
        seat: 0,
        actions: [],
        blocked: [{ groupId: 101, reason: 'landAlreadyPlayed' }],
      },
    });
    const card = screen.getByRole('button', { name: /Test Forest/ });
    fireEvent.click(card);
    expect(props.onNotice).toHaveBeenLastCalledWith('You already played a land this turn');
    expect(props.onCastSpell).not.toHaveBeenCalled();
    expect(props.onPlayLand).not.toHaveBeenCalled();
    expect(props.onCardsLeaving).not.toHaveBeenCalled();
  });

  it('says it from the keyboard too, with the reason the engine gave', () => {
    const props = renderHand({
      hand: [forestGroup(101, '1')],
      order: ['101:0'],
      decisionRequest: {
        kind: 'priority',
        seat: 0,
        actions: [],
        blocked: [{ groupId: 101, reason: 'notEnoughMana' }],
      },
    });
    const card = screen.getByRole('button', { name: /Test Forest/ });
    fireEvent.keyDown(card, { key: 'Enter' });
    expect(props.onNotice).toHaveBeenLastCalledWith('Not enough mana');
    fireEvent.keyDown(card, { key: ' ' });
    expect(props.onNotice).toHaveBeenLastCalledWith('Not enough mana');
    expect(props.onCastSpell).not.toHaveBeenCalled();
    expect(props.onPlayLand).not.toHaveBeenCalled();
  });

  it('says the seat has no priority when it cannot act', () => {
    const props = renderHand({ hand: [forestGroup(101, '1')], order: ['101:0'], canAct: false });
    fireEvent.click(screen.getByRole('button', { name: /Test Forest/ }));
    expect(props.onNotice).toHaveBeenLastCalledWith('You do not have priority');
  });

  it('gives no reason when the engine gave none', () => {
    const props = renderHand({
      hand: [forestGroup(101, '1')],
      order: ['101:0'],
      decisionRequest: { kind: 'priority', seat: 0, actions: [], blocked: [] },
    });
    fireEvent.click(screen.getByRole('button', { name: /Test Forest/ }));
    expect(props.onNotice).toHaveBeenLastCalledWith('This card cannot be cast right now');
  });

  it('discards the exact cards picked, confirmed from the pass control', () => {
    let pick: HandPick | null = null;
    const props = renderHand({
      hand: [forestGroup(5, '3')],
      order: ['5:0', '5:1', '5:2'],
      decisionRequest: { kind: 'discardToHandSize', seat: 0, count: 2, cards: [5] },
      onPickChange: (next) => {
        pick = next;
      },
    });
    const cards = screen.getAllByRole('button', { name: /Test Forest/ });
    fireEvent.click(nth(cards, 2));
    fireEvent.click(nth(cards, 0));
    fireEvent.click(nth(cards, 1));
    expect(screen.getByText(/Discard 2 cards \(2\/2\)/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Confirm' })).toBeNull();
    const ready = pick as HandPick | null;
    expect(ready?.ready).toBe(true);
    act(() => {
      ready?.confirm();
    });
    expect(props.onCardsLeaving).toHaveBeenCalledWith(['5:2', '5:0']);
    expect(props.onConfirmDiscard).toHaveBeenCalledWith([5, 5]);
  });

  it('beholds a matching card with a click, and lights only the matching cards', () => {
    const props = renderHand({
      hand: [forestGroup(5, '1'), forestGroup(6, '1')],
      order: ['5:0', '6:0'],
      decisionRequest: {
        kind: 'chooseBehold',
        seat: 0,
        quality: 'Forest',
        options: [6],
        orPay: null,
        cancellable: true,
        sourceName: '',
        text: '',
      },
      onBehold: vi.fn(),
    });
    const other = screen.getByLabelText(/card 1 of 2/);
    const match = screen.getByLabelText(/card 2 of 2/);
    expect(other).not.toHaveClass('target-legal');
    expect(match).toHaveClass('target-legal');
    fireEvent.click(match);
    expect(props.onBehold).toHaveBeenCalledWith(6);
  });

  it('picks cards from a hand too big to show card by card', () => {
    let pick: HandPick | null = null;
    const props = renderHand({
      hand: [forestGroup(5, '150'), forestGroup(6, '2')],
      order: null,
      decisionRequest: { kind: 'discardToHandSize', seat: 0, count: 3, cards: [5, 6] },
      onPickChange: (next) => {
        pick = next;
      },
    });
    const many = screen.getByRole('button', { name: /^150 Test Forest/ });
    const few = screen.getByRole('button', { name: /^2 Test Forest/ });
    fireEvent.click(many);
    fireEvent.click(many);
    expect(many).toHaveAccessibleName('150 Test Forest (2 selected)');
    expect(many).toHaveTextContent('✓2');
    fireEvent.click(few);
    fireEvent.click(few);
    expect(few).toHaveAccessibleName('2 Test Forest');
    fireEvent.click(few);
    const ready = pick as HandPick | null;
    expect(ready?.ready).toBe(true);
    act(() => {
      ready?.confirm();
    });
    expect(props.onCardsLeaving).toHaveBeenCalledWith([]);
    expect(props.onConfirmDiscard).toHaveBeenCalledWith([5, 5, 6]);
  });

  it('moves a focused card with Alt and the arrow keys', () => {
    const props = renderHand({
      hand: [forestGroup(1, '1'), forestGroup(2, '1')],
      order: ['1:0', '2:1'],
    });
    const first = screen.getByLabelText('Test Forest, card 1 of 2');
    fireEvent.keyDown(first, { key: 'ArrowRight', altKey: true });
    expect(props.onReorder).toHaveBeenCalledWith(['2:1', '1:0']);
    fireEvent.keyDown(first, { key: 'ArrowLeft', altKey: true });
    expect(props.onReorder).toHaveBeenCalledTimes(1);
  });

  it('shows a hand too big to show card by card as one tile per group with a count', () => {
    renderHand({ hand: [forestGroup(9, '1000000000000')], order: null });
    expect(screen.getByLabelText('1,000,000,000,000 Test Forest')).toBeInTheDocument();
    expect(screen.getByText('x1,000,000,000,000')).toBeInTheDocument();
  });

  it('asks about the opening hand, with the buttons in the pass control', () => {
    renderHand({ decisionRequest: { kind: 'mulligan', seat: 0, mulliganCount: 1 } });
    expect(screen.getByText(/Keep opening hand\?/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /keep/i })).toBeNull();
  });

  it('highlights and clicks opening-hand swap cards during mulligan and action cards after mulligans', () => {
    const onMulliganExileAndDraw = vi.fn();
    const onOpeningHandAction = vi.fn();
    const { rerender } = render(
      <HandArea
        hand={[forestGroup(51, '1')]}
        order={['51:0']}
        onReorder={vi.fn()}
        onCardsLeaving={vi.fn()}
        cardCache={cardCache}
        decisionRequest={{
          kind: 'mulligan',
          seat: 0,
          mulliganCount: 0,
          exileAndDrawCards: [51],
        }}
        canAct={true}
        onPlayLand={vi.fn()}
        onMulliganExileAndDraw={onMulliganExileAndDraw}
        onOpeningHandAction={onOpeningHandAction}
        onConfirmBottom={vi.fn()}
        onConfirmDiscard={vi.fn()}
      />,
    );
    const swapCard = screen.getByRole('button', {
      name: /Test Forest.*exile hand and draw/,
    });
    expect(swapCard).toHaveClass('opening-action');
    fireEvent.click(swapCard);
    expect(onMulliganExileAndDraw).toHaveBeenCalledWith(51);

    rerender(
      <HandArea
        hand={[forestGroup(52, '1')]}
        order={['52:0']}
        onReorder={vi.fn()}
        onCardsLeaving={vi.fn()}
        cardCache={cardCache}
        decisionRequest={{
          kind: 'openingHandActions',
          seat: 0,
          cards: [52],
        }}
        canAct={true}
        onPlayLand={vi.fn()}
        onMulliganExileAndDraw={onMulliganExileAndDraw}
        onOpeningHandAction={onOpeningHandAction}
        onConfirmBottom={vi.fn()}
        onConfirmDiscard={vi.fn()}
      />,
    );
    const openingCard = screen.getByRole('button', {
      name: /Test Forest.*opening-hand action/,
    });
    expect(openingCard).toHaveClass('opening-action');
    fireEvent.click(openingCard);
    expect(onOpeningHandAction).toHaveBeenCalledWith(52);
  });

  it('calls onCastSpell when an MDFC with both playLand and castSpell is clicked or activated by keyboard', () => {
    const onCastSpell = vi.fn();
    const props = renderHand({
      hand: [forestGroup(201, '1')],
      order: ['201:0'],
      onCastSpell,
      decisionRequest: {
        kind: 'priority',
        seat: 0,
        actions: [
          { kind: 'playLand', groupId: 201 },
          { kind: 'castSpell', groupId: 201 },
        ],
        blocked: [],
      },
    });
    const card = screen.getByRole('button', { name: /Test Forest.*play or cast/ });
    expect(card).toHaveClass('playable');
    expect(card).toHaveClass('castable');

    fireEvent.click(card);
    expect(onCastSpell).toHaveBeenCalledWith(201);
    expect(props.onPlayLand).not.toHaveBeenCalled();

    fireEvent.keyDown(card, { key: 'Enter' });
    expect(onCastSpell).toHaveBeenCalledTimes(2);

    fireEvent.keyDown(card, { key: ' ' });
    expect(onCastSpell).toHaveBeenCalledTimes(3);
  });

  it('shows an activatable ability badge on a hand card and opens its actions dialog', () => {
    const onActivateAbility = vi.fn();
    const props = renderHand({
      hand: [forestGroup(301, '1')],
      order: ['301:0'],
      onActivateAbility,
      abilityTexts: [
        {
          groupId: 301,
          abilityIndex: 0,
          text: '{2}, Discard this card: Draw a card.',
        },
      ],
      decisionRequest: {
        kind: 'priority',
        seat: 0,
        actions: [
          {
            kind: 'activateAbility',
            groupId: 301,
            abilityIndex: 0,
            qty: '1',
            isManaAbility: false,
          },
        ],
        blocked: [],
      },
    });
    const card = screen.getByRole('button', { name: /Test Forest.*activate ability/ });
    expect(card).toHaveClass('activatable');
    expect(card).toHaveTextContent('Ability');
    fireEvent.click(card);
    expect(screen.getByRole('dialog')).toBeVisible();
    expect(screen.getByText(/Draw a card/)).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: /Draw a card/ }));
    expect(props.onCardsLeaving).toHaveBeenCalledWith(['301:0']);
    expect(onActivateAbility).toHaveBeenCalledWith(301, 0);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('takes the zoom away when the card under the pointer leaves the hand', () => {
    const onHoverCard = vi.fn();
    const onLeaveCard = vi.fn();
    const props: Props = {
      hand: [forestGroup(101, '1')],
      order: ['101:0'],
      onReorder: vi.fn(),
      onCardsLeaving: vi.fn(),
      cardCache,
      decisionRequest: null,
      canAct: true,
      onPlayLand: vi.fn(),
      onCastSpell: vi.fn(),
      onConfirmBottom: vi.fn(),
      onConfirmDiscard: vi.fn(),
      onHoverCard,
      onLeaveCard,
    };
    const { rerender } = render(<HandArea {...props} />);
    fireEvent.mouseEnter(screen.getByLabelText(/Test Forest/));
    expect(onHoverCard).toHaveBeenCalled();
    expect(onLeaveCard).not.toHaveBeenCalled();
    rerender(<HandArea {...props} hand={[]} order={[]} />);
    expect(onLeaveCard).toHaveBeenCalledOnce();
  });
});
