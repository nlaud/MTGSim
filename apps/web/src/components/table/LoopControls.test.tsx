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
  it('renders Record and Stop buttons and handles clicks', () => {
    const onStart = vi.fn();
    const onStop = vi.fn();
    render(
      <LoopControls isRecording={false} onStartRecording={onStart} onStopRecording={onStop} />,
    );

    const recordBtn = screen.getByRole('button', { name: 'Record' });
    const stopBtn = screen.getByRole('button', { name: 'Stop' });

    expect(recordBtn).toBeEnabled();
    expect(stopBtn).toBeDisabled();

    fireEvent.click(recordBtn);
    expect(onStart).toHaveBeenCalledOnce();
  });

  it('shows recording indicator when isRecording is true', () => {
    render(<LoopControls isRecording />);
    expect(screen.getByRole('status')).toHaveTextContent('Recording loop shortcut...');
    expect(screen.getByRole('button', { name: 'Record' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Stop' })).toBeEnabled();
  });

  it('submits repeat count with very large numbers', () => {
    const onRepeat = vi.fn();
    render(<LoopControls onRepeatRecorded={onRepeat} />);

    const input = screen.getByRole('textbox', { name: 'Number of times to repeat' });
    fireEvent.change(input, { target: { value: '1000000' } });

    const repeatBtn = screen.getByRole('button', { name: 'Repeat 1,000,000 times' });
    expect(repeatBtn).toBeEnabled();

    fireEvent.click(repeatBtn);
    expect(onRepeat).toHaveBeenCalledWith('1000000');
  });

  it('accepts 10^30 written out', () => {
    const onRepeat = vi.fn();
    render(<LoopControls onRepeatRecorded={onRepeat} />);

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

  it('displays error message clearly when engine refuses repeat', () => {
    render(<LoopControls errorMessage="A repeated iteration must return to the initial state" />);
    expect(screen.getByRole('alert')).toHaveTextContent(
      'A repeated iteration must return to the initial state',
    );
  });
});
