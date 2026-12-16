import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import * as api from '../api';
import type { CardDetail } from '../generated/CardDetail';
import type { DeckDetail } from '../generated/DeckDetail';
import type { DeckSummary } from '../generated/DeckSummary';
import type { ValidationReport } from '../generated/ValidationReport';
import { DecksScreen } from './DecksScreen';

const syntheticBearDetail: CardDetail = {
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
};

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
        notPlannedDistinct: 0,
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
        faceCard: null,
        cardCount: 11,
        problemCount: 3,
        isLegal: false,
      },
    ]);
    vi.spyOn(api, 'getDeck').mockResolvedValue(mockDeck);
    vi.spyOn(api, 'validateDeck').mockResolvedValue(mockReport);
    vi.spyOn(api, 'fetchCardDetail').mockResolvedValue(syntheticBearDetail);

    render(
      <MemoryRouter initialEntries={['/decks/test-deck']}>
        <Routes>
          <Route path="/decks/:slug" element={<DecksScreen cardData={dummyCardData} />} />
        </Routes>
      </MemoryRouter>,
    );

    expect(await screen.findByRole('heading', { name: 'Test Deck' })).toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: 'Deck name' })).toBeNull();
    const problems = await screen.findByRole('list', { name: 'Deck problems' });
    expect(within(problems).getAllByRole('listitem')).toHaveLength(3);
    expect(problems).toHaveTextContent('5 copies of Synthetic Bear. The limit is 4.');
    expect(problems).toHaveTextContent('11 cards. The minimum is 60.');
    expect(within(problems).getByRole('button', { name: 'Look up on Scryfall' })).toBeVisible();
    expect(within(problems).queryByRole('button', { name: /Edit Deck/ })).toBeNull();
    expect(screen.queryByRole('region', { name: 'Deck validation report' })).toBeNull();
    expect(screen.queryByRole('textbox', { name: 'Decklist input' })).toBeNull();
    expect(screen.getByRole('note', { name: 'Unsupported cards notice' })).toHaveTextContent(
      '2 of 3 not implemented',
    );

    const notImplFlag = screen.getAllByText('Not impl.')[0];
    expect(notImplFlag).toHaveAttribute('title', 'The rules engine does not exist yet.');

    fireEvent.click(within(problems).getByRole('button', { name: 'Edit Line 2 in the decklist' }));
    const dialog = screen.getByRole('dialog', { name: 'Edit decklist' });
    const textarea = within(dialog).getByRole<HTMLTextAreaElement>('textbox', {
      name: 'Decklist input',
    });
    expect(textarea).toHaveFocus();
    expect(textarea.value.slice(textarea.selectionStart, textarea.selectionEnd)).toBe(
      '2 Synthetic Typo',
    );
  });

  const renderDeck = async (
    text = '4 Synthetic Bear',
    entries: ValidationReport['entries'] = [],
    reportFor: (report: ValidationReport) => ValidationReport = (report) => report,
  ) => {
    const report: ValidationReport = {
      format: 'modern',
      entries,
      problems: [],
      totals: {
        deckCount: 0,
        sideboardCount: 0,
        commanderCount: 0,
        unknownCount: 0,
        illegalCount: 0,
        notImplementedDistinct: 0,
        notPlannedDistinct: 0,
        totalDistinctCards: 0,
        problemsCount: 0,
      },
    };
    vi.spyOn(api, 'listDecks').mockResolvedValue([
      {
        slug: 'test-deck',
        name: 'Test Deck',
        format: 'modern',
        faceCard: null,
        cardCount: 4,
        problemCount: 0,
        isLegal: true,
      },
    ]);
    vi.spyOn(api, 'getDeck').mockResolvedValue({
      slug: 'test-deck',
      name: 'Test Deck',
      format: 'modern',
      text,
    });
    vi.spyOn(api, 'validateDeck').mockImplementation(() => Promise.resolve(reportFor(report)));
    const save = vi.spyOn(api, 'saveDeck').mockImplementation((slug, request) =>
      Promise.resolve({
        slug,
        name: request.name ?? 'Test Deck',
        format: request.format,
        text: request.text,
      }),
    );

    render(
      <MemoryRouter initialEntries={['/decks/test-deck']}>
        <Routes>
          <Route path="/decks/:slug" element={<DecksScreen cardData={dummyCardData} />} />
        </Routes>
      </MemoryRouter>,
    );
    expect(await screen.findByRole('heading', { name: 'Test Deck' })).toBeInTheDocument();
    return save;
  };

  it('warns about unsupported cards only when the deck has some', async () => {
    await renderDeck('4 Synthetic Bear', [], (report) => ({
      ...report,
      totals: { ...report.totals, totalDistinctCards: 3 },
    }));
    expect(screen.queryByRole('note', { name: 'Unsupported cards notice' })).toBeNull();
    cleanup();

    await renderDeck('4 Synthetic Bear', [], (report) => ({
      ...report,
      totals: {
        ...report.totals,
        totalDistinctCards: 3,
        notImplementedDistinct: 1,
        notPlannedDistinct: 1,
      },
    }));
    expect(await screen.findByRole('note', { name: 'Unsupported cards notice' })).toHaveTextContent(
      '1 of 3 not implemented, 1 not planned',
    );
  });

  it('shows the Attraction deck apart from the main deck', async () => {
    const entry = (lineNumber: number, name: string, quantity: number, attraction: boolean) => ({
      lineNumber,
      section: 'deck' as const,
      quantity,
      typedName: name,
      resolvedName: name,
      oracleId: null,
      printingId: null,
      faceCount: 1,
      flags: [],
      supportStatus: { status: 'implemented' as const },
      note: null,
      attraction,
    });
    await renderDeck('4 Synthetic Bear', [
      entry(1, 'Synthetic Bear', 4, false),
      entry(2, 'Synthetic Ride', 1, true),
      entry(3, 'Synthetic Slide', 1, true),
    ]);
    expect(await screen.findByText(/^Deck - 4 cards/)).toBeInTheDocument();
    expect(screen.getByText(/^Attraction deck - 2 cards/)).toBeInTheDocument();
  });

  it('shows a spinner on the running action and locks the other deck actions', async () => {
    await renderDeck();
    vi.spyOn(api, 'duplicateDeck').mockReturnValue(new Promise<DeckDetail>(() => undefined));

    const duplicate = screen.getByRole('button', { name: 'Duplicate deck' });
    expect(duplicate).toHaveAttribute('title', 'Duplicate deck');
    expect(duplicate).toHaveTextContent('');
    fireEvent.click(duplicate);

    expect(duplicate).toHaveAttribute('aria-busy', 'true');
    expect(duplicate.querySelector('.spinner')).not.toBeNull();
    expect(duplicate).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Delete deck' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Create new deck' })).toBeDisabled();
  });

  it('renames the deck from its title, and Escape cancels', async () => {
    const save = await renderDeck();

    fireEvent.click(screen.getByRole('button', { name: 'Test Deck' }));
    const input = screen.getByRole('textbox', { name: 'Deck name' });
    expect(input).toHaveValue('Test Deck');
    expect(input).toHaveFocus();
    fireEvent.change(input, { target: { value: 'Old Name' } });
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(screen.getByRole('heading', { name: 'Test Deck' })).toBeInTheDocument();
    expect(save).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Test Deck' }));
    const again = screen.getByRole('textbox', { name: 'Deck name' });
    fireEvent.change(again, { target: { value: '  Renamed Deck ' } });
    fireEvent.keyDown(again, { key: 'Enter' });

    expect(await screen.findByRole('heading', { name: 'Renamed Deck' })).toBeInTheDocument();
    expect(save).toHaveBeenCalledWith('test-deck', {
      name: 'Renamed Deck',
      format: 'modern',
      text: '4 Synthetic Bear',
    });
    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Saved');
    });
  });

  it('updates the saved deck in the list from its validation, without loading the list again', async () => {
    await renderDeck();
    await waitFor(() => {
      expect(api.validateDeck).toHaveBeenCalled();
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(api.listDecks).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Test Deck' }));
    const input = screen.getByRole('textbox', { name: 'Deck name' });
    fireEvent.change(input, { target: { value: 'Renamed Deck' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Saved');
    });
    const list = screen.getByRole('navigation', { name: 'Deck collection' });
    expect(within(list).getByText('Renamed Deck')).toBeInTheDocument();
    expect(within(list).queryByText('Test Deck')).toBeNull();
    expect(api.listDecks).toHaveBeenCalledTimes(1);
  });

  it('lists the saved deck with the validation from a Scryfall lookup', async () => {
    let lookedUp = false;
    vi.spyOn(api, 'lookupCard').mockImplementation(() => {
      lookedUp = true;
      return Promise.resolve(syntheticBearDetail);
    });
    await renderDeck('4 Synthetic Bear', [], (report) =>
      lookedUp
        ? report
        : {
            ...report,
            problems: [
              {
                target: 'Line 1',
                lineNumber: 1,
                message: '"Synthetic Bear" is not in the card data.',
                isUnknown: true,
                unknownName: 'Synthetic Bear',
                candidates: null,
              },
            ],
          },
    );
    const problems = await screen.findByRole('list', { name: 'Deck problems' });

    fireEvent.click(within(problems).getByRole('button', { name: 'Look up on Scryfall' }));
    await waitFor(() => {
      expect(screen.queryByRole('list', { name: 'Deck problems' })).toBeNull();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Test Deck' }));
    const input = screen.getByRole('textbox', { name: 'Deck name' });
    fireEvent.change(input, { target: { value: 'Renamed Deck' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Saved');
    });

    const list = screen.getByRole('navigation', { name: 'Deck collection' });
    const item = within(list).getByText('Renamed Deck').closest('[role="listitem"]');
    expect(item).toHaveTextContent('legal');
    expect(item).not.toHaveTextContent('problem');
  });

  it('saves the decklist when the editor closes, by Save, Escape or a click outside', async () => {
    const save = await renderDeck();
    const openEditor = () => {
      fireEvent.click(screen.getByRole('button', { name: 'Edit decklist' }));
      return screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Decklist input' });
    };

    openEditor();
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    await Promise.resolve();
    expect(save).not.toHaveBeenCalled();

    fireEvent.change(openEditor(), { target: { value: '3 Synthetic Bear' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    await vi.waitFor(() => {
      expect(save).toHaveBeenLastCalledWith('test-deck', {
        name: 'Test Deck',
        format: 'modern',
        text: '3 Synthetic Bear',
      });
    });
    expect(screen.getByRole('button', { name: 'Edit decklist' })).toHaveFocus();

    const textarea = openEditor();
    fireEvent.change(textarea, { target: { value: '2 Synthetic Bear' } });
    fireEvent.keyDown(textarea, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    await vi.waitFor(() => {
      expect(save).toHaveBeenLastCalledWith(
        'test-deck',
        expect.objectContaining({ text: '2 Synthetic Bear' }),
      );
    });

    fireEvent.change(openEditor(), { target: { value: '1 Synthetic Bear' } });
    const backdrop = document.querySelector('.modal-backdrop');
    if (!backdrop) {
      throw new Error('no backdrop');
    }
    fireEvent.mouseDown(screen.getByRole('dialog'));
    fireEvent.click(backdrop);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    fireEvent.mouseDown(backdrop);
    fireEvent.click(backdrop);
    expect(screen.queryByRole('dialog')).toBeNull();
    await vi.waitFor(() => {
      expect(save).toHaveBeenLastCalledWith(
        'test-deck',
        expect.objectContaining({ text: '1 Synthetic Bear' }),
      );
    });
    expect(save).toHaveBeenCalledTimes(3);
  });

  it('saves a format change straight away', async () => {
    const save = await renderDeck();
    fireEvent.change(screen.getByRole('combobox', { name: 'Format selection' }), {
      target: { value: 'legacy' },
    });
    await vi.waitFor(() => {
      expect(save).toHaveBeenCalledWith('test-deck', {
        name: 'Test Deck',
        format: 'legacy',
        text: '4 Synthetic Bear',
      });
    });
  });

  it('groups the deck list by format under subheadings, in format order and by name', async () => {
    const summary = (slug: string, name: string, format: DeckSummary['format']): DeckSummary => ({
      slug,
      name,
      format,
      faceCard: null,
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

  it('tells the player about circled colors [WB] and preserves the suffix when editing, saving and exporting', async () => {
    const initialText = '1 Synthetic Spires [WB]\n59 Synthetic Plains';
    const editedText = '1 Synthetic Spires [UB]\n59 Synthetic Plains';

    vi.spyOn(api, 'listDecks').mockResolvedValue([
      {
        slug: 'circled-deck',
        name: 'Circled Deck',
        format: 'commander',
        faceCard: null,
        cardCount: 60,
        problemCount: 0,
        isLegal: true,
      },
    ]);
    vi.spyOn(api, 'getDeck').mockResolvedValue({
      slug: 'circled-deck',
      name: 'Circled Deck',
      format: 'commander',
      text: initialText,
    });
    vi.spyOn(api, 'validateDeck').mockImplementation((req) => {
      const suffix = req.text.includes('[UB]') ? 'UB' : 'WB';
      return Promise.resolve({
        format: req.format,
        problems: [],
        totals: {
          deckCount: 60,
          sideboardCount: 0,
          commanderCount: 0,
          unknownCount: 0,
          illegalCount: 0,
          notImplementedDistinct: 0,
          notPlannedDistinct: 0,
          totalDistinctCards: 2,
          problemsCount: 0,
        },
        entries: [
          {
            lineNumber: 1,
            section: 'deck',
            quantity: 1,
            typedName: 'Synthetic Spires',
            resolvedName: 'Synthetic Spires',
            oracleId: 'spires-oracle-id',
            printingId: 'spires-printing-id',
            faceCount: 1,
            flags: [],
            supportStatus: { status: 'implemented' },
            note: null,
            circled: suffix,
          },
          {
            lineNumber: 2,
            section: 'deck',
            quantity: 59,
            typedName: 'Synthetic Plains',
            resolvedName: 'Synthetic Plains',
            oracleId: 'plains-oracle-id',
            printingId: 'plains-printing-id',
            faceCount: 1,
            flags: [],
            supportStatus: { status: 'implemented' },
            note: null,
          },
        ],
      });
    });
    vi.spyOn(api, 'fetchCardDetail').mockResolvedValue({
      oracleId: 'spires-oracle-id',
      name: 'Synthetic Spires',
      layout: 'normal',
      manaCost: '',
      cmc: 0,
      typeLine: 'Land',
      oracleText: '{T}: Add one mana of either circled color.',
      colors: [],
      colorIdentity: [],
      keywords: [],
      legalities: { commander: 'legal' },
      power: null,
      toughness: null,
      loyalty: null,
      defense: null,
      defaultPrintingId: 'spires-printing-id',
      faces: [],
      rulings: [],
    });
    const save = vi.spyOn(api, 'saveDeck').mockImplementation((slug, request) =>
      Promise.resolve({
        slug,
        name: request.name ?? 'Circled Deck',
        format: request.format,
        text: request.text,
      }),
    );

    const exportedBlobs: Blob[] = [];
    const createObjectUrlSpy = vi
      .spyOn(URL, 'createObjectURL')
      .mockImplementation((obj: Blob | MediaSource) => {
        if (obj instanceof Blob) {
          exportedBlobs.push(obj);
        }
        return 'blob:test-export';
      });
    const revokeObjectUrlSpy = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => undefined);
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, 'click')
      .mockImplementation(() => undefined);

    render(
      <MemoryRouter initialEntries={['/decks/circled-deck']}>
        <Routes>
          <Route path="/decks/:slug" element={<DecksScreen cardData={dummyCardData} />} />
        </Routes>
      </MemoryRouter>,
    );

    const notice = await screen.findByRole('note', { name: 'Circled colors notice' });
    expect(notice).toHaveTextContent('Synthetic Spires [WB]');
    expect(notice).toHaveTextContent('Commander color identity');

    const spiresTile = screen.getByRole('button', { name: '1 copy of Synthetic Spires' });
    expect(within(spiresTile).getByText('[WB]')).toBeInTheDocument();

    const viewer = screen.getByRole('complementary', { name: 'Details for Synthetic Spires' });
    expect(viewer).toHaveTextContent('Circled colors');
    expect(viewer).toHaveTextContent('[WB]');

    fireEvent.click(screen.getByRole('button', { name: 'Edit decklist' }));
    const textarea = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Decklist input' });
    expect(textarea.value).toBe(initialText);
    fireEvent.change(textarea, { target: { value: editedText } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => {
      expect(save).toHaveBeenCalledWith('circled-deck', {
        name: 'Circled Deck',
        format: 'commander',
        text: editedText,
      });
    });

    await waitFor(() => {
      expect(screen.getByRole('note', { name: 'Circled colors notice' })).toHaveTextContent(
        'Synthetic Spires [UB]',
      );
    });

    fireEvent.click(screen.getByRole('button', { name: 'Export decklist' }));
    expect(createObjectUrlSpy).toHaveBeenCalledTimes(1);
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(revokeObjectUrlSpy).toHaveBeenCalledWith('blob:test-export');
    const exportedText = await exportedBlobs[0]?.text();
    expect(exportedText).toBe(editedText);
  });
});
