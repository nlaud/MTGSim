import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { CardDataBanner } from './CardDataBanner';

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

  it('renders updating banner with progress bar and bytes', () => {
    render(
      <CardDataBanner
        cardStatus={{
          state: 'updating',
          cardDataDate: null,
          lastCheckTime: null,
          progress: {
            phase: 'downloading',
            bytesDone: 32925286n, // ~31.4 MB
            bytesTotal: 85144371n, // ~81.2 MB
            fileIndex: 2,
            fileCount: 3,
            currentFile: 'default-cards.jsonl.gz',
          },
          lastError: null,
        }}
        isChecking={true}
        onTriggerUpdate={vi.fn()}
      />,
    );

    expect(screen.getByText(/Downloading card data/)).toBeInTheDocument();
    expect(screen.getByText(/31.4 of 81.2 MB - file 2 of 3/)).toBeInTheDocument();
  });

  it('renders the import with a moving bar instead of the last download numbers', () => {
    const { container } = render(
      <CardDataBanner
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
        isChecking={false}
        onTriggerUpdate={vi.fn()}
      />,
    );

    expect(screen.getByText('Importing card data')).toBeInTheDocument();
    expect(screen.queryByText(/Downloading/)).toBeNull();
    expect(screen.queryByText(/MB/)).toBeNull();
    expect(container.querySelector('.track.indeterminate')).not.toBeNull();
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
