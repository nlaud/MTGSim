import { render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import * as api from './api';

/** The footer status. The table can show a status of its own, such as loading decks. */
function footer(): HTMLElement {
  const el = document.querySelector<HTMLElement>('footer.footer');
  if (!el) {
    throw new Error('No footer');
  }
  return el;
}

describe('App', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.spyOn(api, 'listDecks').mockResolvedValue([]);
    vi.spyOn(api, 'fetchCardStatus').mockResolvedValue({
      state: 'ready',
      cardDataDate: '2026-11-16',
      lastCheckTime: null,
      progress: null,
      lastError: null,
    });
  });

  it('renders loading state initially', () => {
    // A promise that never settles keeps the app in the loading state without a timer.
    const pending = new Promise<string>(() => undefined);
    vi.spyOn(api, 'fetchEngineVersion').mockReturnValue(pending);

    render(<App />);

    expect(footer()).toHaveTextContent('Engine ...');
    expect(screen.getByText('MTGSim')).toBeInTheDocument();
    expect(screen.getByText('Start a New Game')).toBeInTheDocument();
  });

  it('renders version shown state when loaded successfully', async () => {
    vi.spyOn(api, 'fetchEngineVersion').mockResolvedValue('0.1.0');

    render(<App />);

    const versionElement = await screen.findByText('0.1.0');
    expect(versionElement).toBeInTheDocument();
    expect(versionElement).toHaveClass('version-accent');
    expect(footer()).toHaveTextContent('Engine 0.1.0');
  });

  it('renders server unreachable state when request fails', async () => {
    vi.spyOn(api, 'fetchEngineVersion').mockRejectedValue(new Error('Cannot reach the server'));
    vi.spyOn(api, 'fetchCardStatus').mockRejectedValue(new Error('Cannot reach the server'));

    render(<App />);

    const errorElement = await screen.findByText('Cannot reach the server');
    expect(errorElement).toBeInTheDocument();
    expect(errorElement).toHaveClass('error-danger');
    expect(footer()).toHaveTextContent('Cannot reach the server');
  });
});
