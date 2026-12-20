import { describe, expect, it } from 'vitest';
import { footerHidden } from './footerHidden';

describe('footerHidden', () => {
  const hidden = (path: string, query = '') => footerHidden(path, new URLSearchParams(query));

  it('hides the footer while a game is open', () => {
    expect(hidden('/', 'game=abc')).toBe(true);
  });

  it('hides the footer in the replay viewer', () => {
    expect(hidden('/replays', 'run=alpha&game=3')).toBe(true);
    expect(hidden('/replays', 'open=file')).toBe(true);
  });

  it('keeps the footer on the other screens', () => {
    expect(hidden('/')).toBe(false);
    expect(hidden('/replays')).toBe(false);
    expect(hidden('/replays', 'run=alpha&view=games')).toBe(false);
    expect(hidden('/decks')).toBe(false);
  });
});
