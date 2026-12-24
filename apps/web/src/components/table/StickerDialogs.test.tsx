import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { StickerPositionDialog, StickerSheetDialog } from './StickerDialogs';

const dark = { id: 1, kind: { name: 'Dark' }, ticketCost: 0 };
const big = { id: 2, kind: { powerToughness: [5, 5] as [number, number] }, ticketCost: 2 };

describe('StickerSheetDialog', () => {
  it('lists the stickers, blocks one that costs too much and confirms the chosen one', () => {
    const onConfirm = vi.fn();
    render(
      <StickerSheetDialog
        options={[
          { sticker: dark, affordable: true },
          { sticker: big, affordable: false },
        ]}
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByRole('radio', { name: /Power and toughness sticker: 5\/5/ })).toBeDisabled();
    const confirm = screen.getByRole('button', { name: /Confirm/ });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('radio', { name: /Name sticker: Dark/ }));
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith(1);
    expect(screen.queryByRole('button', { name: 'No sticker' })).not.toBeInTheDocument();
  });

  it('lets a spell be cast without a sticker', () => {
    const onDecline = vi.fn();
    render(
      <StickerSheetDialog
        options={[{ sticker: dark, affordable: true }]}
        onConfirm={vi.fn()}
        onDecline={onDecline}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'No sticker' }));
    expect(onDecline).toHaveBeenCalledOnce();
  });
});

describe('StickerPositionDialog', () => {
  it('offers every name and confirms the position', () => {
    const onConfirm = vi.fn();
    render(
      <StickerPositionDialog
        sticker={dark}
        names={['Dark Test Bear', 'Test Dark Bear', 'Test Bear Dark']}
        onConfirm={onConfirm}
      />,
    );
    fireEvent.click(screen.getByRole('radio', { name: /Test Dark Bear/ }));
    fireEvent.click(screen.getByRole('button', { name: /Confirm/ }));
    expect(onConfirm).toHaveBeenCalledWith(1);
  });
});
