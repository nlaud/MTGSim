import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { OptionalAbilityDialog } from './OptionalAbilityDialog';

describe('OptionalAbilityDialog', () => {
  it('asks about a resolving ability', () => {
    render(<OptionalAbilityDialog sourceName="Test Scribe" onAnswer={vi.fn()} />);
    expect(screen.getByText('You may do this when the ability resolves.')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('Do what Test Scribe says?');
  });

  it('asks the question of the request when it is one', () => {
    render(
      <OptionalAbilityDialog
        sourceName="Test Scribe"
        ability={{ name: 'Test Scribe', text: 'Discard a card?' }}
        onAnswer={vi.fn()}
      />,
    );
    expect(screen.getAllByText('Discard a card?')).toHaveLength(1);
    expect(screen.queryByText('Do what Test Scribe says?')).toBeNull();
  });

  it('says what soulbond offers', () => {
    render(
      <OptionalAbilityDialog
        sourceName="Test Packmate"
        ability={{ name: 'Test Packmate', text: 'Soulbond' }}
        onAnswer={vi.fn()}
      />,
    );
    expect(screen.getByRole('status')).toHaveTextContent(
      'Pair Test Packmate with another creature?',
    );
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
