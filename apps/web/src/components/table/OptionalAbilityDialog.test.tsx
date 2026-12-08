import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { OptionalAbilityDialog } from './OptionalAbilityDialog';

describe('OptionalAbilityDialog', () => {
  it('asks about a resolving ability', () => {
    render(<OptionalAbilityDialog sourceName="Test Scribe" onAnswer={vi.fn()} />);
    expect(screen.getByText('You may do this when the ability resolves.')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('Do what Test Scribe says?');
  });

  it('asks whether to skip a step, and answers', () => {
    const onAnswer = vi.fn();
    render(<OptionalAbilityDialog sourceName="Test Fast" skipsStep onAnswer={onAnswer} />);
    expect(screen.getByText('You may skip this step before it begins.')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('Skip the step?');
    fireEvent.click(screen.getByRole('button', { name: 'Yes' }));
    expect(onAnswer).toHaveBeenCalledWith(true);
  });
});
