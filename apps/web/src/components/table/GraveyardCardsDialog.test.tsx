import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { GraveyardCardsDialog } from './GraveyardCardsDialog';
import { exileLabel, limitHint } from './graveyardCards';

function box(boxes: HTMLElement[], index: number): HTMLElement {
  const found = boxes[index];
  if (!found) throw new Error(`no checkbox ${index.toString()}`);
  return found;
}

describe('GraveyardCardsDialog', () => {
  it('draws without a pick and dredges the picked card', () => {
    const onConfirm = vi.fn();
    const options = [{ id: 7, name: 'Test Mole', qty: 1, dredge: 2 }];
    render(<GraveyardCardsDialog options={options} max={1} onConfirm={onConfirm} />);
    fireEvent.click(screen.getByRole('button', { name: /Draw a card/ }));
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: /Dredge: mill 2 cards/ }));
    expect(onConfirm.mock.calls).toEqual([[[]], [[7]]]);
  });

  it('labels the answer by how many cards go', () => {
    expect(exileLabel(0)).toBe('Exile none');
    expect(exileLabel(0, true)).toBe('Exile');
    expect(limitHint(3, 3)).toBe('Selected: 0 / 3 cards');
    expect(limitHint(undefined, 2, 0, 1)).toBe('Selected: 1 / 2+ cards');
    expect(exileLabel(1)).toBe('Exile 1 card');
    expect(exileLabel(3)).toBe('Exile 3 cards');
  });

  it('names what each card pays for with delve', () => {
    const options = [{ id: 7, name: 'Test Bear', qty: 3 }];
    render(<GraveyardCardsDialog options={options} delves max={2} onConfirm={vi.fn()} />);
    expect(screen.getByRole('dialog', { name: /Delve/ })).toBeTruthy();
    expect(screen.getByRole('status').textContent).toBe('Each card pays for {1}. Up to 2 cards.');
  });

  it('exiles nothing when no card is chosen', () => {
    const onConfirm = vi.fn();
    render(
      <GraveyardCardsDialog
        options={[{ id: 7, name: 'Test Bear', qty: 1 }]}
        sourceName="Test Ghoul"
        onConfirm={onConfirm}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /Exile none/ }));
    expect(onConfirm).toHaveBeenLastCalledWith([]);
  });

  it('keeps to the limit of a cost, and can give up the cast', () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(
      <GraveyardCardsDialog
        options={[
          { id: 7, name: 'Test Bear', qty: 1 },
          { id: 9, name: 'Test Cat', qty: 1 },
        ]}
        max={1}
        onCancel={onCancel}
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByRole('status')).toHaveTextContent('Up to 1 card.');
    const boxes = screen.getAllByRole('checkbox');
    fireEvent.click(box(boxes, 0));
    fireEvent.click(box(boxes, 1));
    expect(box(boxes, 0)).toHaveAttribute('aria-checked', 'false');
    fireEvent.click(screen.getByRole('button', { name: /Exile 1 card/ }));
    expect(onConfirm).toHaveBeenLastCalledWith([9]);
    fireEvent.click(screen.getByRole('button', { name: /Cancel/ }));
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it('answers with the cards that are ticked, once for each card of a pile', () => {
    const onConfirm = vi.fn();
    render(
      <GraveyardCardsDialog
        options={[
          { id: 7, name: 'Test Bear', qty: 2 },
          { id: 9, name: 'Test Cat', qty: 1 },
        ]}
        onConfirm={onConfirm}
      />,
    );
    const boxes = screen.getAllByRole('checkbox');
    expect(boxes).toHaveLength(3);
    fireEvent.click(box(boxes, 0));
    fireEvent.click(box(boxes, 1));
    fireEvent.click(box(boxes, 2));
    fireEvent.click(box(boxes, 2));
    fireEvent.click(screen.getByRole('button', { name: /Exile 2 cards/ }));
    expect(onConfirm).toHaveBeenLastCalledWith([7, 7]);
  });
});
