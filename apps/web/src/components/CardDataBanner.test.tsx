import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { CardDataBanner, CardUpdateOverlay } from './CardDataBanner';

describe('CardDataBanner', () => {
  it('renders no data banner with download button', () => {
    const onTrigger = vi.fn();
    render(
      <CardDataBanner
        cardStatus={{
          state: 'none',
          cardDataDate: null,
          lastCheckTime: null,
          progress: null,
          lastError: null,
        }}
        isChecking={false}
        onTriggerUpdate={onTrigger}
      />,
    );

    expect(screen.getByText('Card data is not downloaded.')).toBeInTheDocument();
    expect(screen.getByText(/The download is about 112 MB from Scryfall/)).toBeInTheDocument();
    const btn = screen.getByRole('button', { name: 'Download card data' });
    fireEvent.click(btn);
    expect(onTrigger).toHaveBeenCalledTimes(1);
  });

  it('covers the page with the download progress while card data downloads', () => {
    render(
      <CardUpdateOverlay
        cardStatus={{
          state: 'updating',
          cardDataDate: null,
          lastCheckTime: null,
          progress: {
            phase: 'downloading',
            bytesDone: 32925286n,
            bytesTotal: 85144371n,
            fileIndex: 2,
            fileCount: 3,
            currentFile: 'default-cards.jsonl.gz',
          },
          lastError: null,
        }}
      />,
    );

    expect(screen.getByRole('alertdialog', { name: 'Downloading card data' })).toBeInTheDocument();
    expect(screen.getByText(/31.4 of 81.2 MB - file 2 of 3/)).toBeInTheDocument();
  });

  it('renders the import with a moving bar instead of the last download numbers', () => {
    render(
      <CardUpdateOverlay
        cardStatus={{
          state: 'updating',
          cardDataDate: '2026-11-16',
          lastCheckTime: null,
          progress: {
            phase: 'importing',
            bytesDone: 0n,
            bytesTotal: null,
            fileIndex: 3,
            fileCount: 3,
            currentFile: null,
          },
          lastError: null,
        }}
      />,
    );

    expect(screen.getByRole('alertdialog', { name: 'Importing card data' })).toBeInTheDocument();
    expect(screen.queryByText(/Downloading/)).toBeNull();
    expect(screen.queryByText(/MB/)).toBeNull();
    expect(document.querySelector('.import-card .track.indeterminate')).not.toBeNull();
  });

  it('leaves the page usable when no update runs', () => {
    render(
      <CardUpdateOverlay
        cardStatus={{
          state: 'ready',
          cardDataDate: '2026-11-16',
          lastCheckTime: null,
          progress: null,
          lastError: null,
        }}
      />,
    );

    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('renders error banner with reason and retry button', () => {
    const onTrigger = vi.fn();
    render(
      <CardDataBanner
        cardStatus={{
          state: 'ready',
          cardDataDate: '2026-11-16',
          lastCheckTime: null,
          progress: null,
          lastError: 'connection refused',
        }}
        isChecking={false}
        onTriggerUpdate={onTrigger}
      />,
    );

    expect(screen.getByText(/Card update error:/)).toBeInTheDocument();
    expect(screen.getByText(/connection refused/)).toBeInTheDocument();
    const btn = screen.getByRole('button', { name: 'Retry update' });
    fireEvent.click(btn);
    expect(onTrigger).toHaveBeenCalledTimes(1);
  });

  it('renders nothing when card data is ready with no error', () => {
    const { container } = render(
      <CardDataBanner
        cardStatus={{
          state: 'ready',
          cardDataDate: '2026-11-16',
          lastCheckTime: null,
          progress: null,
          lastError: null,
        }}
        isChecking={false}
        onTriggerUpdate={vi.fn()}
      />,
    );

    expect(container).toBeEmptyDOMElement();
  });
});
