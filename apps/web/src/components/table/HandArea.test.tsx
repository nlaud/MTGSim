import { act, fireEvent, render, screen } from '@testing-library/react';
import type { ComponentProps } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import { HandArea } from './HandArea';
import type { HandPick } from './HandArea';

const testForest = {
  oracleId: 'test-forest-id',
  name: 'Test Forest',
  manaCost: '',
  typeLine: 'Land',
  oracleText: '',
  keywords: [],
  power: null,
  toughness: null,
  loyalty: null,
  defense: null,
  defaultPrintingId: 'test-forest-printing',
  faces: [],
} as unknown as CardDetail;

const cardCache: Record<string, CardDetail> = { 'test-forest-id': testForest };

function forestGroup(id: number, qty: string): GroupView {
  return {
    id,
    qty,
    pinned: false,
    state: {
      kind: { kind: 'card', value: 'test-forest-id' },
      owner: 0,
      controller: 0,
      tapped: false,
      faceDown: false,
      summoningSick: false,
      counters: {},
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
      trace: [],
      abilities: [],
      cardTypes: ['land'],
      supertypes: [],
      subtypes: [],
      colors: [],
      xValue: null,
      chosenModes: [],
      kickerPaid: false,
      castWithFlashback: false,
    },
  };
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
    onConfirmBottom: vi.fn(),
    onConfirmDiscard: vi.fn(),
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
    expect(screen.getAllByRole('listitem')).toHaveLength(3);
    expect(screen.getByLabelText('Test Forest, card 2 of 3')).toBeInTheDocument();
    expect(document.querySelector('.hand .count')).toBeNull();
  });

  it('plays the clicked land and reports that card as leaving', () => {
    const props = renderHand({
      hand: [forestGroup(101, '2')],
      order: ['101:0', '101:1'],
      decisionRequest: { kind: 'priority', seat: 0, actions: [{ kind: 'playLand', groupId: 101 }] },
    });
    const cards = screen.getAllByRole('button', { name: /Test Forest/ });
    expect(cards[1]).toHaveClass('playable');
    fireEvent.click(nth(cards, 1));
    expect(props.onCardsLeaving).toHaveBeenCalledWith(['101:1']);
    expect(props.onPlayLand).toHaveBeenCalledWith(101, '101:1');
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
    // A third pick is refused: only two cards are owed.
    fireEvent.click(nth(cards, 1));
    expect(screen.getByText(/Discard 2 cards \(2\/2\)/)).toBeInTheDocument();
    // The hand has no Confirm of its own: the pass control shows it, ready now.
    expect(screen.queryByRole('button', { name: 'Confirm' })).toBeNull();
    const ready = pick as HandPick | null;
    expect(ready?.ready).toBe(true);
    act(() => {
      ready?.confirm();
    });
    expect(props.onCardsLeaving).toHaveBeenCalledWith(['5:2', '5:0']);
    expect(props.onConfirmDiscard).toHaveBeenCalledWith([5, 5]);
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
});
