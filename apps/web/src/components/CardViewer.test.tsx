import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { CardDetail } from '../generated/CardDetail';
import type { ResolvedDeckEntry } from '../generated/ResolvedDeckEntry';
import { CardViewer } from './CardViewer';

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

    const detail: CardDetail = {
      oracleId: 'bear-oracle-id',
      name: 'Synthetic Bear',
      layout: 'normal',
      manaCost: '{1}{G}',
      cmc: 2,
      typeLine: 'Creature - Synthetic Bear',
      oracleText: 'When Synthetic Bear enters the battlefield, target player smiles.',
      colors: ['G'],
      colorIdentity: ['G'],
      keywords: [],
      legalities: { modern: 'legal', standard: 'not_legal' },
      power: '2',
      toughness: '2',
      loyalty: null,
      defense: null,
      defaultPrintingId: 'bear-print-id',
      faces: [],
      rulings: [
        {
          publishedAt: '2026-01-01',
          source: 'synthetic',
          comment: 'Synthetic ruling for testing purposes only.',
        },
      ],
    };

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
    expect(screen.getByText('The rules engine does not exist yet.')).toBeInTheDocument();

    // Rulings collapsible
    const rulingsBtn = screen.getByRole('button', { name: 'Toggle rulings' });
    fireEvent.click(rulingsBtn);
    expect(screen.getByText(/Synthetic ruling for testing purposes only/)).toBeInTheDocument();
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

    const detail: CardDetail = {
      oracleId: 'day-oracle-id',
      name: 'Synthetic Day // Synthetic Night',
      layout: 'transform',
      manaCost: '{1}{W}',
      cmc: 2,
      typeLine: 'Creature',
      oracleText: '',
      colors: ['W'],
      colorIdentity: ['W'],
      keywords: ['Transform'],
      legalities: { modern: 'legal' },
      power: '2',
      toughness: '2',
      loyalty: null,
      defense: null,
      defaultPrintingId: 'day-print-id',
      faces: [
        {
          faceIndex: 0,
          name: 'Synthetic Day',
          manaCost: '{1}{W}',
          typeLine: 'Creature - Human',
          oracleText: 'At the beginning of upkeep, transform Synthetic Day.',
          power: '2',
          toughness: '2',
        },
        {
          faceIndex: 1,
          name: 'Synthetic Night',
          manaCost: '',
          typeLine: 'Creature - Werewolf',
          oracleText: 'Synthetic Night has trample.',
          power: '4',
          toughness: '4',
        },
      ],
      rulings: [],
    };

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
