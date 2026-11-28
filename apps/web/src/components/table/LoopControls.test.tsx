import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { LoopControls } from './LoopControls';
import { formatRepeatCount } from './loopUtils';

describe('formatRepeatCount', () => {
  it('formats small and very large numbers with commas', () => {
    expect(formatRepeatCount('1000')).toBe('1,000');
    expect(formatRepeatCount('1000000')).toBe('1,000,000');
    const tenToThirty = '1' + '0'.repeat(30);
    expect(formatRepeatCount(tenToThirty)).toBe('1,000,000,000,000,000,000,000,000,000,000');
    expect(formatRepeatCount('000')).toBe('');
  });
});

describe('LoopControls', () => {
  it('renders collapsed round icon button and expands on hover or focus', () => {
    render(<LoopControls />);

    const trigger = screen.getByRole('button', { name: 'Loop shortcuts' });
    expect(trigger).toBeInTheDocument();
    expect(trigger).toHaveAttribute('aria-expanded', 'false');

    // Hover expands
    fireEvent.mouseEnter(trigger);
    expect(trigger).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('button', { name: 'Record' })).toBeVisible();

    const container = trigger.closest('.loop-controls');
    expect(container).not.toBeNull();

    // Mouse leave collapses
    if (container) {
      fireEvent.mouseLeave(container);
    }
    expect(trigger).toHaveAttribute('aria-expanded', 'false');

    // Focus expands
    fireEvent.focus(trigger);
    expect(trigger).toHaveAttribute('aria-expanded', 'true');

    // Blur collapses
    if (container) {
      fireEvent.blur(container, { relatedTarget: document.body });
    }
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
  });

  it('shows recording state dot even when collapsed', () => {
    render(<LoopControls isRecording />);
    expect(screen.getByRole('status', { name: 'Recording loop shortcut' })).toBeInTheDocument();
  });

  it('renders Record and Stop buttons and handles clicks after hovering the icon', () => {
    const onStart = vi.fn();
    const onStop = vi.fn();
    render(
      <LoopControls isRecording={false} onStartRecording={onStart} onStopRecording={onStop} />,
    );

    const trigger = screen.getByRole('button', { name: 'Loop shortcuts' });
    fireEvent.mouseEnter(trigger);

    const recordBtn = screen.getByRole('button', { name: 'Record' });
    const stopBtn = screen.getByRole('button', { name: 'Stop' });

    expect(recordBtn).toBeEnabled();
    expect(stopBtn).toBeDisabled();

    fireEvent.click(recordBtn);
    expect(onStart).toHaveBeenCalledOnce();
  });

  it('shows recording indicator when isRecording is true after hovering the icon', () => {
    render(<LoopControls isRecording />);

    const trigger = screen.getByRole('button', { name: 'Loop shortcuts' });
    fireEvent.mouseEnter(trigger);

    expect(screen.getByText('Recording loop shortcut...')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Record' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeEnabled();
  });

  it('submits repeat count with very large numbers after focusing the icon', () => {
    const onRepeat = vi.fn();
    render(<LoopControls onRepeatRecorded={onRepeat} />);

    const trigger = screen.getByRole('button', { name: 'Loop shortcuts' });
    fireEvent.focus(trigger);

    const input = screen.getByRole('textbox', { name: 'Number of times to repeat' });
    fireEvent.change(input, { target: { value: '1000000' } });

    const repeatBtn = screen.getByRole('button', { name: 'Repeat 1,000,000 times' });
    expect(repeatBtn).toBeEnabled();

    fireEvent.click(repeatBtn);
    expect(onRepeat).toHaveBeenCalledWith('1000000');
  });

  it('accepts 10^30 written out after hovering the icon', () => {
    const onRepeat = vi.fn();
    render(<LoopControls onRepeatRecorded={onRepeat} />);

    const trigger = screen.getByRole('button', { name: 'Loop shortcuts' });
    fireEvent.mouseEnter(trigger);

    const tenToThirty = '1' + '0'.repeat(30);
    const input = screen.getByRole('textbox', { name: 'Number of times to repeat' });
    fireEvent.change(input, { target: { value: tenToThirty } });

    expect(
      screen.getByRole('button', {
        name: 'Repeat 1,000,000,000,000,000,000,000,000,000,000 times',
      }),
    ).toBeInTheDocument();

    const form = input.closest('form');
    expect(form).not.toBeNull();
    if (form) {
      fireEvent.submit(form);
    }
    expect(onRepeat).toHaveBeenCalledWith(tenToThirty);
  });

  it('displays error message clearly when engine refuses repeat after hovering the icon', () => {
    render(<LoopControls errorMessage="A repeated iteration must return to the initial state" />);

    const trigger = screen.getByRole('button', { name: 'Loop shortcuts' });
    fireEvent.mouseEnter(trigger);

    expect(screen.getByRole('alert')).toHaveTextContent(
      'A repeated iteration must return to the initial state',
    );
  });
});
