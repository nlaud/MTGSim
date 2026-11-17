import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { CardImage } from './CardImage';

describe('CardImage', () => {
  it('shimmers until the image arrives, and again for a new image', () => {
    const { rerender } = render(<CardImage src="/api/images/a/0/grid" alt="Synthetic Bear" />);
    const img = screen.getByRole('img', { name: 'Synthetic Bear' });
    expect(img).toHaveClass('card-img', 'loading');

    fireEvent.load(img);
    expect(img).toHaveClass('loaded');
    expect(img).not.toHaveClass('loading');

    rerender(<CardImage src="/api/images/b/0/grid" alt="Synthetic Bear" />);
    expect(img).toHaveClass('loading');
  });
});
