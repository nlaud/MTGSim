import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { formatCheckTime } from '../time';
import { Footer } from './Footer';

describe('Footer', () => {
  it('formats check times correctly', () => {
    expect(formatCheckTime(null)).toBeNull();
    expect(formatCheckTime('20:10')).toBe('checked 20:10');

    // Earlier date (e.g. 2026-11-12)
    const earlierDate = '2026-11-12T14:30:00Z';
    expect(formatCheckTime(earlierDate)).toBe('checked 2026-11-12');

    // Today's date
    const today = new Date();
    const isoToday = today.toISOString();
    const hours = today.getHours().toString().padStart(2, '0');
    const minutes = today.getMinutes().toString().padStart(2, '0');
    expect(formatCheckTime(isoToday)).toBe(`checked ${hours}:${minutes}`);
  });

  it('renders no card data state with download button', () => {
    const onTrigger = vi.fn();
    render(
      <Footer
        engineVersion="0.1.0"
        cardStatus={{
          state: 'none',
          cardDataDate: null,
          lastCheckTime: null,
          progress: null,
          lastError: null,
        }}
        serverError={null}
        isChecking={false}
        notice={null}
        onTriggerUpdate={onTrigger}
      />,
    );

    expect(screen.getByRole('status')).toHaveTextContent('Engine 0.1.0');
    expect(screen.getByText('No card data')).toBeInTheDocument();
    const btn = screen.getByRole('button', { name: 'Download card data' });
    expect(btn).toBeInTheDocument();

    fireEvent.click(btn);
    expect(onTrigger).toHaveBeenCalledTimes(1);
  });

  it('renders card data date with check for updates button', () => {
    const onTrigger = vi.fn();
    render(
      <Footer
        engineVersion="0.1.0"
        cardStatus={{
          state: 'ready',
          cardDataDate: '2026-11-16',
          lastCheckTime: '22:10',
          progress: null,
          lastError: null,
        }}
        serverError={null}
        isChecking={false}
        notice={null}
        onTriggerUpdate={onTrigger}
      />,
    );

    expect(screen.getByText('2026-11-16')).toBeInTheDocument();
    expect(screen.getByText(/checked 22:10/)).toBeInTheDocument();
    const btn = screen.getByRole('button', { name: 'Check for updates' });
    expect(btn).toBeInTheDocument();

    fireEvent.click(btn);
    expect(onTrigger).toHaveBeenCalledTimes(1);
  });

  it('renders updating state with progress and disables button', () => {
    render(
      <Footer
        engineVersion="0.1.0"
        cardStatus={{
          state: 'updating',
          cardDataDate: '2026-11-16',
          lastCheckTime: null,
          progress: {
            phase: 'downloading',
            bytesDone: 1000n,
            bytesTotal: 2000n,
            fileIndex: 2,
            fileCount: 3,
            currentFile: 'cards.jsonl.gz',
          },
          lastError: null,
        }}
        serverError={null}
        isChecking={true}
        notice={null}
        onTriggerUpdate={vi.fn()}
      />,
    );

    expect(screen.getByText(/Updating card data, file 2 of 3/)).toBeInTheDocument();
  });

  it('renders the import phase instead of a file number', () => {
    render(
      <Footer
        engineVersion="0.1.0"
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
        serverError={null}
        isChecking={false}
        notice={null}
        onTriggerUpdate={vi.fn()}
      />,
    );

    expect(screen.getByText('Updating card data, importing')).toBeInTheDocument();
  });

  it('renders error state with reason in danger color', () => {
    render(
      <Footer
        engineVersion="0.1.0"
        cardStatus={{
          state: 'ready',
          cardDataDate: '2026-11-16',
          lastCheckTime: null,
          progress: null,
          lastError: 'HTTP 503 Service Unavailable',
        }}
        serverError={null}
        isChecking={false}
        notice={null}
        onTriggerUpdate={vi.fn()}
      />,
    );

    const errorEl = screen.getByText(/Update failed: HTTP 503/);
    expect(errorEl).toHaveClass('error-danger');
  });
});
