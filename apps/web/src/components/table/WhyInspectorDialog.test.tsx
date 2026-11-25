import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { GroupView } from '../../generated/GroupView';
import { WhyInspectorDialog } from './WhyInspectorDialog';
import { makeGroupView, makeObjectViewState } from './testGroups';

function sampleGroup(): GroupView {
  return makeGroupView(5, {
    state: makeObjectViewState({
      kind: { kind: 'card', value: 'bear-id' },
      effectivePower: 3,
      effectiveToughness: 3,
      effectiveKeywords: ['trample'],
      cardTypes: ['creature'],
      subtypes: ['Bear'],
      colors: ['green'],
      trace: [
        {
          layer: 'copy',
          effectId: null,
          sourceGroup: 5,
          sourceName: 'Synthetic Bear',
          timestamp: 10n,
          characteristic: 'base',
          valueAfter: '2/2',
        },
        {
          layer: 'pt7cModify',
          effectId: 100,
          sourceGroup: 2,
          sourceName: 'Synthetic Anthem',
          timestamp: 20n,
          characteristic: 'Pt7cModify',
          valueAfter: '3/3',
        },
        {
          layer: 'ability',
          effectId: 101,
          sourceGroup: 2,
          sourceName: 'Synthetic Anthem',
          timestamp: 20n,
          characteristic: 'Ability',
          valueAfter: '["trample"]',
        },
      ],
    }),
  });
}

describe('WhyInspectorDialog', () => {
  it('renders characteristics trace steps', () => {
    render(
      <WhyInspectorDialog group={sampleGroup()} cardName="Synthetic Bear" onClose={vi.fn()} />,
    );

    expect(screen.getByText('Characteristics Trace: Synthetic Bear')).toBeInTheDocument();
    expect(
      screen.getByText('Rule 613 layer evaluation trace (3 steps recorded)'),
    ).toBeInTheDocument();
    expect(screen.getByText('Printed')).toBeInTheDocument();
    expect(screen.getAllByText('3/3').length).toBeGreaterThan(0);
    expect(screen.getAllByText('Synthetic Anthem').length).toBeGreaterThan(0);
    expect(screen.getByText('Layer 7c (Modify P/T)')).toBeInTheDocument();
  });

  it('filters by category tab', () => {
    render(
      <WhyInspectorDialog group={sampleGroup()} cardName="Synthetic Bear" onClose={vi.fn()} />,
    );

    // Click Abilities tab
    fireEvent.click(screen.getByRole('tab', { name: /abilities/i }));
    expect(screen.getByText('Layer 6 (Ability)')).toBeInTheDocument();
    expect(screen.queryByText('Layer 7c (Modify P/T)')).not.toBeInTheDocument();
  });

  it('closes on Space key', () => {
    const onClose = vi.fn();
    render(
      <WhyInspectorDialog group={sampleGroup()} cardName="Synthetic Bear" onClose={onClose} />,
    );

    fireEvent.keyDown(window, { key: ' ', code: 'Space' });
    expect(onClose).toHaveBeenCalled();
  });

  it('shows the art it is given, which is the copied art for a copy', () => {
    render(
      <WhyInspectorDialog
        group={sampleGroup()}
        cardName="Synthetic Bear"
        artUrl="/api/images/copied-printing/0/grid"
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByRole('img', { name: 'Synthetic Bear' })).toHaveAttribute(
      'src',
      '/api/images/copied-printing/0/grid',
    );
  });
});
