import { describe, expect, it } from 'vitest';
import { cardImageUrl } from './api';

describe('cardImageUrl', () => {
  it('carries a version, so that a browser does not keep an image it cached before', () => {
    expect(cardImageUrl('a b', 1, 'grid')).toBe('/api/images/a%20b/1/grid?v=2');
  });
});
