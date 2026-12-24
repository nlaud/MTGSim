import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { ResolvedDeckEntry } from '../generated/ResolvedDeckEntry';
import { CardViewer } from './CardViewer';
import { makeCardDetail } from './table/testGroups';

describe('CardViewer', () => {
  it('renders empty message when no entry is selected', () => {
    render(<CardViewer entry={null} cardDetail={null} currentFormat="modern" isLoading={false} />);

    expect(screen.getByText('Select a card to view its details.')).toBeInTheDocument();
  });

  it('renders single-face card with text mana cost, oracle text and support status', () => {
    const entry: ResolvedDeckEntry = {
      lineNumber: 1,
      section: 'deck',
      quantity: 4,
      typedName: 'Synthetic Bear',
      resolvedName: 'Synthetic Bear',
      oracleId: 'bear-oracle-id',
      printingId: 'bear-print-id',
      faceCount: 1,
      flags: [],
      supportStatus: {
        status: 'unimplemented',
        reason: 'The rules engine does not exist yet.',
      },
      note: null,
    };

    const detail = makeCardDetail('Synthetic Bear', {
      oracleId: 'bear-oracle-id',
      manaCost: '{1}{G}',
      cmc: 2,
      typeLine: 'Creature - Synthetic Bear',
      oracleText: 'When Synthetic Bear enters the battlefield, target player smiles.',
      colors: ['G'],
      colorIdentity: ['G'],
      legalities: { modern: 'legal', standard: 'not_legal' },
      power: '2',
      toughness: '2',
      defaultPrintingId: 'bear-print-id',
      rulings: [
        {
          publishedAt: '2026-01-01',
          source: 'synthetic',
          comment: 'Synthetic ruling for testing purposes only.',
        },
      ],
    });

    render(
      <CardViewer entry={entry} cardDetail={detail} currentFormat="modern" isLoading={false} />,
    );

    expect(screen.getByText('Synthetic Bear')).toBeInTheDocument();
    expect(screen.getByText('{1}{G}')).toBeInTheDocument();
    expect(screen.getByText('Creature - Synthetic Bear')).toBeInTheDocument();
    expect(
      screen.getByText('When Synthetic Bear enters the battlefield, target player smiles.'),
    ).toBeInTheDocument();
    expect(screen.getByText('Not implemented')).toBeInTheDocument();
    expect(screen.getByText(/Why:/i)).toBeInTheDocument();
    expect(screen.getByText('The rules engine does not exist yet.')).toBeInTheDocument();

    const rulingsBtn = screen.getByRole('button', { name: 'Toggle rulings' });
    fireEvent.click(rulingsBtn);
    expect(screen.getByText(/Synthetic ruling for testing purposes only/)).toBeInTheDocument();
  });

  it('shows a not planned card with its reason and hides the legality of freeform', () => {
    const entry: ResolvedDeckEntry = {
      lineNumber: 1,
      section: 'deck',
      quantity: 1,
      typedName: 'Synthetic Relic',
      resolvedName: 'Synthetic Relic',
      oracleId: 'relic-oracle-id',
      printingId: 'relic-print-id',
      faceCount: 1,
      flags: ['Not planned'],
      supportStatus: { status: 'notPlanned', reason: 'Not legal in any supported format.' },
      note: null,
    };
    const detail = makeCardDetail('Synthetic Relic', {
      oracleId: 'relic-oracle-id',
      typeLine: 'Artifact',
      legalities: {},
      defaultPrintingId: 'relic-print-id',
    });

    render(
      <CardViewer entry={entry} cardDetail={detail} currentFormat="freeform" isLoading={false} />,
    );

    expect(screen.getByText('Not planned')).toHaveClass('flag', 'planned-out');
    expect(screen.getByText(/Not legal in any supported format\./)).toHaveClass('why-line');
    expect(screen.queryByText('freeform')).toBeNull();
    expect(screen.queryByText('Unknown')).toBeNull();
  });

  it('renders two-sided card with Turn over button', () => {
    const entry: ResolvedDeckEntry = {
      lineNumber: 2,
      section: 'deck',
      quantity: 1,
      typedName: 'Synthetic Day',
      resolvedName: 'Synthetic Day // Synthetic Night',
      oracleId: 'day-oracle-id',
      printingId: 'day-print-id',
      faceCount: 2,
      flags: [],
      supportStatus: {
        status: 'unimplemented',
        reason: 'The rules engine does not exist yet.',
      },
      note: null,
    };

    const detail = makeCardDetail('Synthetic Day // Synthetic Night', {
      oracleId: 'day-oracle-id',
      layout: 'transform',
      manaCost: '{1}{W}',
      cmc: 2,
      colors: ['W'],
      colorIdentity: ['W'],
      keywords: ['Transform'],
      legalities: { modern: 'legal' },
      power: '2',
      toughness: '2',
      defaultPrintingId: 'day-print-id',
      faces: [
        {
          colorIndicator: [],
          faceIndex: 0,
          name: 'Synthetic Day',
          manaCost: '{1}{W}',
          typeLine: 'Creature - Human',
          oracleText: 'At the beginning of upkeep, transform Synthetic Day.',
          power: '2',
          toughness: '2',
          loyalty: null,
          defense: null,
        },
        {
          colorIndicator: [],
          faceIndex: 1,
          name: 'Synthetic Night',
          manaCost: '',
          typeLine: 'Creature - Werewolf',
          oracleText: 'Synthetic Night has trample.',
          power: '4',
          toughness: '4',
          loyalty: null,
          defense: null,
        },
      ],
    });

    render(
      <CardViewer entry={entry} cardDetail={detail} currentFormat="modern" isLoading={false} />,
    );

    const turnBtn = screen.getByRole('button', { name: 'Turn over to Synthetic Night' });
    expect(turnBtn).toHaveAttribute('title', 'Turn over');
    expect(screen.getByRole('heading', { name: 'Synthetic Day' })).toBeInTheDocument();
    expect(screen.getByRole('img', { name: 'Synthetic Day, large view' })).toBeInTheDocument();

    fireEvent.click(turnBtn);
    expect(screen.getByRole('button', { name: 'Turn over to Synthetic Day' })).toBe(turnBtn);
    expect(screen.getByRole('heading', { name: 'Synthetic Night' })).toBeInTheDocument();
    expect(screen.getByRole('img', { name: 'Synthetic Night, large view' })).toBeInTheDocument();
    expect(turnBtn.closest('.viewer-card')?.querySelector('.viewer-flipper')).toHaveClass(
      'flipped',
    );
  });
});
