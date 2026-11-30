import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { CommandZoneDialog } from './CommandZoneDialog';

describe('CommandZoneDialog', () => {
  it('renders correctly and answers move or leave', () => {
    const onAnswer = vi.fn();
    const onAlwaysMoveChange = vi.fn();

    render(
      <CommandZoneDialog
        cardName="Invented Hero"
        zone={{ kind: 'graveyard', seat: 0 }}
        alwaysMove={false}
        onAlwaysMoveChange={onAlwaysMoveChange}
        onAnswer={onAnswer}
      />,
    );

    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByText('Commander: Invented Hero')).toBeInTheDocument();
    expect(
      screen.getByText('Invented Hero is in your graveyard. You may put it into the command zone.'),
    ).toBeInTheDocument();

    const alwaysCheckbox = screen.getByRole('checkbox', {
      name: 'Always move it to the command zone',
    });
    expect(alwaysCheckbox).not.toBeChecked();
    fireEvent.click(alwaysCheckbox);
    expect(onAlwaysMoveChange).toHaveBeenCalledWith(true);

    const leaveBtn = screen.getByRole('button', { name: 'Leave it in the graveyard' });
    fireEvent.click(leaveBtn);
    expect(onAnswer).toHaveBeenCalledWith(false);

    const moveBtn = screen.getByRole('button', { name: 'Move to the command zone' });
    fireEvent.click(moveBtn);
    expect(onAnswer).toHaveBeenCalledWith(true);
  });

  it('renders appropriate subtitle when commander would go to hand or library', () => {
    const onAnswer = vi.fn();
    render(
      <CommandZoneDialog
        cardName="Invented Hero"
        zone={{ kind: 'hand', seat: 0 }}
        alwaysMove={true}
        onAlwaysMoveChange={vi.fn()}
        onAnswer={onAnswer}
      />,
    );

    expect(
      screen.getByText(
        'Invented Hero would go to your hand. You may put it into the command zone instead.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Put it into your hand' })).toBeInTheDocument();
  });
});
