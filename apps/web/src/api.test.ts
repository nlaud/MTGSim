import { describe, expect, it } from 'vitest';
import { cardImageUrl } from './api';

describe('cardImageUrl', () => {
  it('carries a version, so that a browser does not keep an image it cached before', () => {
    // Version 1 had no query. A browser may hold a wrong image under it for a year.
    expect(cardImageUrl('a b', 1, 'grid')).toBe('/api/images/a%20b/1/grid?v=2');
  });
});
