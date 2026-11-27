import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { TriggerGroupView } from '../../generated/TriggerGroupView';
import { TriggerOrderDialog } from './TriggerOrderDialog';

const testGroups: TriggerGroupView[] = [
  {
    sourceId: 1,
    sourceName: 'Synthetic Raider',
    abilityIndex: 0,
    qty: '1',
    text: 'Whenever ~ attacks, draw a card.',
  },
  {
    sourceId: 2,
    sourceName: 'Synthetic Vanguard',
    abilityIndex: 0,
    qty: '1',
    text: 'At the beginning of your upkeep, gain 1 life.',
  },
];

describe('TriggerOrderDialog', () => {
  it('renders triggers with move buttons', () => {
    render(<TriggerOrderDialog groups={testGroups} onConfirm={vi.fn()} />);
    expect(screen.getByText('Order Simultaneous Triggers')).toBeInTheDocument();
    expect(screen.getByText('Synthetic Raider')).toBeInTheDocument();
    expect(screen.getByText('Synthetic Vanguard')).toBeInTheDocument();
    expect(screen.getByText('Resolves last')).toBeInTheDocument();
    expect(screen.getByText('Resolves first')).toBeInTheDocument();
  });

  it('shows the text of each ability beside its source', () => {
    render(<TriggerOrderDialog groups={testGroups} onConfirm={vi.fn()} />);
    expect(screen.getByText('Whenever Synthetic Raider attacks, draw a card.')).toBeInTheDocument();
    expect(screen.getByText('At the beginning of your upkeep, gain 1 life.')).toBeInTheDocument();
  });

  it('allows moving an item down and confirms reordered list', () => {
    const onConfirm = vi.fn();
    render(<TriggerOrderDialog groups={testGroups} onConfirm={onConfirm} />);

    // Move first item down
    const downBtn = screen.getByRole('button', { name: /move synthetic raider down/i });
    fireEvent.click(downBtn);

    // Confirm order
    const confirmBtn = screen.getByRole('button', { name: /confirm trigger order/i });
    fireEvent.click(confirmBtn);

    expect(onConfirm).toHaveBeenCalledWith([1, 0]);
  });

  it('confirms order on Space key press', () => {
    const onConfirm = vi.fn();
    render(<TriggerOrderDialog groups={testGroups} onConfirm={onConfirm} />);

    fireEvent.keyDown(window, { key: ' ', code: 'Space' });
    expect(onConfirm).toHaveBeenCalledWith([0, 1]);
  });
});
