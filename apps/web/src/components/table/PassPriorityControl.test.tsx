import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { PassPriorityControl } from './PassPriorityControl';

describe('PassPriorityControl', () => {
  it('names the seat with priority and passes on click', () => {
    const onPass = vi.fn();
    render(<PassPriorityControl priorityPlayerName="Seat 2" canPass onPass={onPass} />);
    expect(screen.getByText('Seat 2 has priority')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Pass priority' }));
    expect(onPass).toHaveBeenCalledOnce();
  });

  it('names the seat that must decide and offers to view the table as that seat', () => {
    const onView = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        waitingFor="Seat 3"
        onViewWaitingSeat={onView}
      />,
    );
    expect(screen.getByText('Waiting for Seat 3')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Pass priority' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'View as Seat 3' }));
    expect(onView).toHaveBeenCalledOnce();
  });

  it('says the game is over', () => {
    render(
      <PassPriorityControl priorityPlayerName={null} canPass={false} onPass={vi.fn()} gameOver />,
    );
    expect(screen.getByText('Game over')).toBeInTheDocument();
  });

  it('shows the pass mode and toggles full control on click', () => {
    const onToggle = vi.fn();
    const { rerender } = render(
      <PassPriorityControl
        priorityPlayerName="Seat 1"
        canPass
        onPass={vi.fn()}
        fullControl={false}
        controlSeatName="Seat 1"
        onToggleFullControl={onToggle}
      />,
    );
    const mode = screen.getByRole('button', { name: /Seat 1: Auto pass/ });
    expect(mode).toHaveAttribute('aria-pressed', 'false');
    fireEvent.click(mode);
    expect(onToggle).toHaveBeenCalledOnce();

    rerender(
      <PassPriorityControl
        priorityPlayerName="Seat 1"
        canPass
        onPass={vi.fn()}
        fullControl
        controlSeatName="Seat 1"
        onToggleFullControl={onToggle}
      />,
    );
    expect(screen.getByRole('button', { name: /Seat 1: Full control/ })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
  });

  it('names the choice the table waits for when nobody holds priority', () => {
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        choiceText="Seat 1 discards to hand size"
      />,
    );
    expect(screen.getByText('Seat 1 discards to hand size')).toBeInTheDocument();
  });

  it('passes priority on Space, but not while typing or on a repeat', () => {
    const onPass = vi.fn();
    render(
      <>
        <input aria-label="Some field" />
        <PassPriorityControl priorityPlayerName="Seat 1" canPass onPass={onPass} />
      </>,
    );
    fireEvent.keyDown(document.body, { code: 'Space', key: ' ' });
    expect(onPass).toHaveBeenCalledOnce();
    fireEvent.keyDown(screen.getByLabelText('Some field'), { code: 'Space', key: ' ' });
    fireEvent.keyDown(document.body, { code: 'Space', key: ' ', repeat: true });
    expect(onPass).toHaveBeenCalledOnce();
  });

  it('presses the confirm button of an open dialog instead of passing', () => {
    const onPass = vi.fn();
    const onConfirm = vi.fn();
    render(
      <>
        <div role="dialog" aria-modal="true">
          <input aria-label="How many" inputMode="numeric" />
          <button type="button" data-space-primary="" onClick={onConfirm}>
            Attack with 3
          </button>
        </div>
        <PassPriorityControl priorityPlayerName="Seat 1" canPass onPass={onPass} />
      </>,
    );
    fireEvent.keyDown(screen.getByLabelText('How many'), { code: 'Space', key: ' ' });
    expect(onConfirm).toHaveBeenCalledOnce();
    expect(onPass).not.toHaveBeenCalled();
  });

  it('passes on Space with focus left on a clicked button, and leaves a tabbed one alone', () => {
    const onPass = vi.fn();
    const onOther = vi.fn();
    render(
      <>
        <button type="button" onClick={onOther}>
          Other
        </button>
        <PassPriorityControl priorityPlayerName="Seat 1" canPass onPass={onPass} />
      </>,
    );
    const other = screen.getByRole('button', { name: 'Other' });
    fireEvent.pointerDown(other);
    other.focus();
    const down = new KeyboardEvent('keydown', {
      code: 'Space',
      key: ' ',
      bubbles: true,
      cancelable: true,
    });
    other.dispatchEvent(down);
    expect(onPass).toHaveBeenCalledOnce();
    expect(down.defaultPrevented).toBe(true);
    fireEvent.keyDown(document.body, { key: 'Tab', code: 'Tab' });
    const tabbed = new KeyboardEvent('keydown', {
      code: 'Space',
      key: ' ',
      bubbles: true,
      cancelable: true,
    });
    other.dispatchEvent(tabbed);
    expect(onPass).toHaveBeenCalledOnce();
    expect(tabbed.defaultPrevented).toBe(false);
  });

  it('does nothing on Space when passing is not allowed', () => {
    const onPass = vi.fn();
    render(<PassPriorityControl priorityPlayerName={null} canPass={false} onPass={onPass} />);
    fireEvent.keyDown(document.body, { code: 'Space', key: ' ' });
    expect(onPass).not.toHaveBeenCalled();
  });

  it('confirms attackers on Space during declare attackers', () => {
    const onConfirm = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        isDeclareAttackers
        attackCount="2"
        onConfirmAttackers={onConfirm}
      />,
    );
    fireEvent.keyDown(document.body, { code: 'Space', key: ' ' });
    expect(onConfirm).toHaveBeenCalledOnce();
  });

  it('shows what the declared attackers cost to attack', () => {
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        isDeclareAttackers
        attackCount="2"
        attackCost={4}
        onConfirmAttackers={vi.fn()}
      />,
    );
    expect(screen.getByText('Declare attackers (pay 4)')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Attack (2) and pay 4' })).toBeTruthy();
  });

  it('shows what the declared blockers cost to block', () => {
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        isDeclareBlockers
        blockCount="1"
        blockCost={1}
        onConfirmBlockers={vi.fn()}
      />,
    );
    expect(screen.getByText('Declare blockers (pay 1)')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Block (1) and pay 1' })).toBeTruthy();
  });

  it('shows Keep and Mulligan in place of Pass priority, and keeps on Space', () => {
    const onKeep = vi.fn();
    const onMulligan = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        mulligan={{ onKeep, onMulligan }}
      />,
    );
    expect(screen.queryByRole('button', { name: 'Pass priority' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Mulligan' }));
    expect(onMulligan).toHaveBeenCalledOnce();
    fireEvent.keyDown(document.body, { code: 'Space', key: ' ' });
    expect(onKeep).toHaveBeenCalledOnce();
  });

  it('shows Done in place of Pass priority for opening-hand actions, and confirms on Space', () => {
    const onDone = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        openingHand={{ count: 1, onDone }}
      />,
    );
    expect(screen.queryByRole('button', { name: 'Pass priority' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Done opening-hand actions' }));
    expect(onDone).toHaveBeenCalledOnce();
    fireEvent.keyDown(document.body, { code: 'Space', key: ' ' });
    expect(onDone).toHaveBeenCalledTimes(2);
  });

  it('confirms a choice of cards in place of Pass priority', () => {
    const confirm = vi.fn();
    const { rerender } = render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        confirmPick={{ ready: false, label: 'Confirm', confirm }}
      />,
    );
    expect(screen.getByRole('button', { name: 'Confirm' })).toBeDisabled();
    rerender(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        confirmPick={{ ready: true, label: 'Confirm', confirm }}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(confirm).toHaveBeenCalledOnce();
  });

  it('says what the target to choose can be', () => {
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        isTargeting
        targetCount={1}
        totalTargets={2}
        targetText="Choose target (2/2): a creature controlled by Seat 3"
      />,
    );
    expect(
      screen.getByText('Choose target (2/2): a creature controlled by Seat 3'),
    ).toBeInTheDocument();
  });

  it('lets the player stop choosing "up to" targets', () => {
    const done = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        isTargeting
        onDoneTargets={done}
        targetCount={0}
        totalTargets={1}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /No target/ }));
    expect(done).toHaveBeenCalledOnce();
  });

  it('shows the rules text of the spell or ability that asks for targets', () => {
    render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        isTargeting
        targetText="Choose target: any target"
        targetAbility={{
          name: 'Synthetic Flare',
          text: 'Synthetic Flare deals 2 damage to any target.',
        }}
      />,
    );
    const ability = screen.getByLabelText('Rules text');
    expect(ability).toHaveTextContent('Synthetic Flare');
    expect(ability).toHaveTextContent('Synthetic Flare deals 2 damage to any target.');
  });

  it('asks for a pick on the board with its rules text and a button that waits for it', () => {
    const onConfirm = vi.fn();
    const { rerender } = render(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        boardPick={{
          status: 'Sacrifice 1: creature (0/1 chosen)',
          ability: { name: 'Test Altar', text: 'Draw two cards.' },
          confirm: { label: 'Sacrifice', ready: false, onConfirm },
        }}
      />,
    );
    expect(screen.getByText('Sacrifice 1: creature (0/1 chosen)')).toBeInTheDocument();
    expect(screen.getByLabelText('Rules text')).toHaveTextContent('Draw two cards.');
    expect(screen.getByRole('button', { name: 'Sacrifice' })).toBeDisabled();
    expect(screen.queryByRole('button', { name: 'Pass priority' })).toBeNull();
    rerender(
      <PassPriorityControl
        priorityPlayerName={null}
        canPass={false}
        onPass={vi.fn()}
        boardPick={{
          status: 'Sacrifice 1: creature (1/1 chosen)',
          confirm: { label: 'Sacrifice', ready: true, onConfirm },
        }}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Sacrifice' }));
    expect(onConfirm).toHaveBeenCalledOnce();
  });

  describe('a proposed shortcut', () => {
    const renderShortcut = (times = '1000000') => {
      const onAccept = vi.fn();
      const onShorten = vi.fn();
      render(
        <PassPriorityControl
          priorityPlayerName={null}
          canPass={false}
          onPass={vi.fn()}
          shortcut={{ proposerName: 'Seat 1', times, shortened: false, onAccept, onShorten }}
        />,
      );
      return { onAccept, onShorten };
    };

    it('says who proposes it and takes the place of Pass priority', () => {
      renderShortcut();
      expect(screen.getByText(/Seat 1 repeats the loop/)).toBeInTheDocument();
      expect(screen.queryByRole('button', { name: 'Pass priority' })).toBeNull();
    });

    it('accepts with one click', () => {
      const { onAccept } = renderShortcut();
      fireEvent.click(screen.getByRole('button', { name: 'Accept the shortcut' }));
      expect(onAccept).toHaveBeenCalledOnce();
    });

    it('shortens to a smaller number, and only a smaller one', () => {
      const { onShorten } = renderShortcut('10');
      const shorten = screen.getByRole('button', { name: 'Shorten the shortcut' });
      expect(shorten).toBeDisabled();
      const input = screen.getByLabelText('Shorten to this many repeats');
      fireEvent.change(input, { target: { value: '10' } });
      expect(shorten).toBeDisabled();
      fireEvent.change(input, { target: { value: '0' } });
      expect(shorten).toBeEnabled();
      fireEvent.change(input, { target: { value: '3' } });
      fireEvent.click(shorten);
      expect(onShorten).toHaveBeenCalledWith('3');
    });
  });

  it('cancels target picking on Escape unless a window is open', () => {
    const onCancelCast = vi.fn();
    render(
      <PassPriorityControl
        priorityPlayerName="Seat 1"
        canPass={false}
        onPass={vi.fn()}
        isTargeting
        onCancelCast={onCancelCast}
      />,
    );
    expect(screen.getByRole('button', { name: 'Cancel' })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(onCancelCast).toHaveBeenCalledTimes(1);

    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    document.body.append(dialog);
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(onCancelCast).toHaveBeenCalledTimes(1);
    dialog.remove();
  });

  it('shows the perspective switch button when controlling another seat', () => {
    const onSwitch = vi.fn();
    const { rerender } = render(
      <PassPriorityControl
        priorityPlayerName="Seat 2"
        canPass={false}
        onPass={vi.fn()}
        perspectiveSwitch={{
          label: 'Switch to Seat 2',
          title: 'Switch perspective between Seat 1 and Seat 2',
          isControlledView: false,
          onSwitch,
        }}
      />,
    );
    const btn = screen.getByRole('button', { name: 'Switch to Seat 2' });
    expect(btn).toHaveAttribute('aria-pressed', 'false');
    fireEvent.click(btn);
    expect(onSwitch).toHaveBeenCalledOnce();

    rerender(
      <PassPriorityControl
        priorityPlayerName="Seat 2"
        canPass
        onPass={vi.fn()}
        perspectiveSwitch={{
          label: 'Back to Seat 1',
          title: 'Switch perspective between Seat 1 and Seat 2',
          isControlledView: true,
          onSwitch,
        }}
      />,
    );
    const backBtn = screen.getByRole('button', { name: 'Back to Seat 1' });
    expect(backBtn).toHaveAttribute('aria-pressed', 'true');
  });
});
