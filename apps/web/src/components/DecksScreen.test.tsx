import { fireEvent, render, screen, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import * as api from '../api';
import type { DeckDetail } from '../generated/DeckDetail';
import type { DeckSummary } from '../generated/DeckSummary';
import type { ValidationReport } from '../generated/ValidationReport';
import { DecksScreen } from './DecksScreen';

describe('DecksScreen', () => {
  const dummyCardData = {
    engineVersion: '0.1.0',
    cardStatus: {
      state: 'ready',
      cardDataDate: '2026-11-16',
      lastCheckTime: null,
      progress: null,
      lastError: null,
    },
    serverError: null,
    isChecking: false,
    notice: null,
    startUpdate: vi.fn(),
    refreshStatus: vi.fn(),
  };

  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it('renders validation report with problems, totals, and grid flags', async () => {
    const mockDeck: DeckDetail = {
      slug: 'test-deck',
      name: 'Test Deck',
      format: 'modern',
      text: '5 Synthetic Bear\n2 Synthetic Typo\n4 Synthetic Plains',
    };

    const mockReport: ValidationReport = {
      format: 'modern',
      problems: [
        {
          target: 'Line 1',
          lineNumber: 1,
          message: '5 copies of Synthetic Bear. The limit is 4.',
          isUnknown: false,
          unknownName: null,
          candidates: null,
        },
        {
          target: 'Line 2',
          lineNumber: 2,
          message: '"Synthetic Typo" is not in the card data.',
          isUnknown: true,
          unknownName: 'Synthetic Typo',
          candidates: ['Synthetic Bear'],
        },
        {
          target: 'Deck',
          lineNumber: null,
          message: '11 cards. The minimum is 60.',
          isUnknown: false,
          unknownName: null,
          candidates: null,
        },
      ],
      totals: {
        deckCount: 11,
        sideboardCount: 0,
        commanderCount: 0,
        unknownCount: 1,
        illegalCount: 1,
        notImplementedDistinct: 2,
        totalDistinctCards: 3,
        problemsCount: 3,
      },
      entries: [
        {
          lineNumber: 1,
          section: 'deck',
          quantity: 5,
          typedName: 'Synthetic Bear',
          resolvedName: 'Synthetic Bear',
          oracleId: 'bear-oracle-id',
          printingId: 'bear-printing-id',
          faceCount: 1,
          flags: ['illegal'],
          supportStatus: {
            status: 'unimplemented',
            reason: 'The rules engine does not exist yet.',
          },
          note: null,
        },
        {
          lineNumber: 2,
          section: 'deck',
          quantity: 2,
          typedName: 'Synthetic Typo',
          resolvedName: null,
          oracleId: null,
          printingId: null,
          faceCount: 1,
          flags: ['unknown'],
          supportStatus: {
            status: 'unimplemented',
            reason: 'The rules engine does not exist yet.',
          },
          note: null,
        },
        {
          lineNumber: 3,
          section: 'deck',
          quantity: 4,
          typedName: 'Synthetic Plains',
          resolvedName: 'Synthetic Plains',
          oracleId: 'syn-plains-oracle-id',
          printingId: 'syn-plains-printing-id',
          faceCount: 1,
          flags: [],
          supportStatus: {
            status: 'unimplemented',
            reason: 'The rules engine does not exist yet.',
          },
          note: null,
        },
      ],
    };

    vi.spyOn(api, 'listDecks').mockResolvedValue([
      {
        slug: 'test-deck',
        name: 'Test Deck',
        format: 'modern',
        cardCount: 11,
        problemCount: 3,
        isLegal: false,
      },
    ]);
    vi.spyOn(api, 'getDeck').mockResolvedValue(mockDeck);
    vi.spyOn(api, 'validateDeck').mockResolvedValue(mockReport);
    vi.spyOn(api, 'fetchCardDetail').mockResolvedValue({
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
      legalities: { modern: 'legal' },
      power: '2',
      toughness: '2',
      loyalty: null,
      defense: null,
      defaultPrintingId: 'bear-printing-id',
      faces: [],
      rulings: [],
    });

    render(
      <MemoryRouter initialEntries={['/decks/test-deck']}>
        <Routes>
          <Route path="/decks/:slug" element={<DecksScreen cardData={dummyCardData} />} />
        </Routes>
      </MemoryRouter>,
    );

    // Check deck name and problems in report
    expect(await screen.findByDisplayValue('Test Deck')).toBeInTheDocument();
    expect(
      await screen.findByText('5 copies of Synthetic Bear. The limit is 4.', {}, { timeout: 3000 }),
    ).toBeInTheDocument();
    expect(screen.getByText('Look up on Scryfall')).toBeInTheDocument();

    // Check totals
    expect(screen.getAllByText('Deck').length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText('Unknown').length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText('Illegal').length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText('Not implemented').length).toBeGreaterThanOrEqual(1);
  });

  it('shows a spinner on the running action and locks the other deck actions', async () => {
    const emptyReport: ValidationReport = {
      format: 'modern',
      entries: [],
      problems: [],
      totals: {
        deckCount: 0,
        sideboardCount: 0,
        commanderCount: 0,
        unknownCount: 0,
        illegalCount: 0,
        notImplementedDistinct: 0,
        totalDistinctCards: 0,
        problemsCount: 0,
      },
    };
    vi.spyOn(api, 'listDecks').mockResolvedValue([
      {
        slug: 'test-deck',
        name: 'Test Deck',
        format: 'modern',
        cardCount: 0,
        problemCount: 0,
        isLegal: true,
      },
    ]);
    vi.spyOn(api, 'getDeck').mockResolvedValue({
      slug: 'test-deck',
      name: 'Test Deck',
      format: 'modern',
      text: '',
    });
    vi.spyOn(api, 'validateDeck').mockResolvedValue(emptyReport);
    // The save never finishes, so the pending state stays on screen.
    vi.spyOn(api, 'saveDeck').mockReturnValue(new Promise<DeckDetail>(() => undefined));

    render(
      <MemoryRouter initialEntries={['/decks/test-deck']}>
        <Routes>
          <Route path="/decks/:slug" element={<DecksScreen cardData={dummyCardData} />} />
        </Routes>
      </MemoryRouter>,
    );
    expect(await screen.findByDisplayValue('Test Deck')).toBeInTheDocument();

    const save = screen.getByRole('button', { name: 'Save deck' });
    fireEvent.click(save);

    expect(save).toHaveTextContent('Saving');
    expect(save).toHaveAttribute('aria-busy', 'true');
    expect(save.querySelector('.spinner')).not.toBeNull();
    expect(save).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Duplicate deck' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Delete deck' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Create new deck' })).toBeDisabled();
  });

  it('groups the deck list by format under subheadings, in format order and by name', async () => {
    const summary = (slug: string, name: string, format: DeckSummary['format']): DeckSummary => ({
      slug,
      name,
      format,
      cardCount: 60,
      problemCount: 0,
      isLegal: true,
    });
    vi.spyOn(api, 'listDecks').mockResolvedValue([
      summary('zeta-cmd', 'Zeta Commander', 'commander'),
      summary('beta-modern', 'beta modern', 'modern'),
      summary('alpha-cmd', 'Alpha Commander', 'commander'),
      summary('alpha-modern', 'Alpha Modern', 'modern'),
      summary('scratch', 'Scratch', 'freeform'),
    ]);
    vi.spyOn(api, 'getDeck').mockReturnValue(new Promise<DeckDetail | null>(() => undefined));
    vi.spyOn(api, 'validateDeck').mockReturnValue(new Promise<ValidationReport>(() => undefined));

    render(
      <MemoryRouter initialEntries={['/decks/alpha-modern']}>
        <Routes>
          <Route path="/decks/:slug" element={<DecksScreen cardData={dummyCardData} />} />
        </Routes>
      </MemoryRouter>,
    );

    const rail = screen.getByRole('navigation', { name: 'Deck collection' });
    await within(rail).findByText('Zeta Commander');

    const groups = within(rail).getAllByRole('region');
    expect(groups.map((g) => g.getAttribute('aria-labelledby'))).toEqual([
      'deck-group-modern',
      'deck-group-commander',
      'deck-group-freeform',
    ]);
    const namesIn = (group: HTMLElement) =>
      within(group)
        .getAllByRole('listitem')
        .map((item) => item.querySelector('b')?.textContent);
    expect(namesIn(within(rail).getByRole('region', { name: 'Modern' }))).toEqual([
      'Alpha Modern',
      'beta modern',
    ]);
    expect(namesIn(within(rail).getByRole('region', { name: 'Commander' }))).toEqual([
      'Alpha Commander',
      'Zeta Commander',
    ]);
    expect(namesIn(within(rail).getByRole('region', { name: 'Freeform' }))).toEqual(['Scratch']);
  });
});
