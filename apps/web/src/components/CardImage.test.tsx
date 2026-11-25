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
    const next = screen.getByRole('img', { name: 'Synthetic Bear' });
    expect(next).toHaveClass('loading');
    expect(next).toHaveAttribute('src', '/api/images/b/0/grid');
  });

  it('never keeps the image of one card in the element of another', () => {
    const { rerender } = render(
      <CardImage src="/api/images/a/0/grid" alt="Synthetic Bear" priority />,
    );
    const first = screen.getByRole('img');
    expect(first).toHaveAttribute('src', '/api/images/a/0/grid');
    rerender(<CardImage src="/api/images/b/0/grid" alt="Synthetic Wolf" priority />);
    const second = screen.getByRole('img');
    expect(second).toHaveAttribute('src', '/api/images/b/0/grid');
    expect(second).not.toBe(first);
    expect(screen.getAllByRole('img')).toHaveLength(1);
  });

  it('gives each of many cards its own image', () => {
    const ids = Array.from({ length: 40 }, (_, i) => `synthetic-${i.toString()}`);
    render(
      <div>
        {ids.map((id) => (
          <CardImage key={id} src={`/api/images/${id}/0/grid`} alt={id} priority />
        ))}
      </div>,
    );
    for (const id of ids) {
      expect(screen.getByRole('img', { name: id })).toHaveAttribute(
        'src',
        `/api/images/${id}/0/grid`,
      );
    }
  });
});
