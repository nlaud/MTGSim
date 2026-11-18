import { describe, expect, it } from 'vitest';
import { playCombatDamageSmash } from './combatAnimation';

describe('combatAnimation', () => {
  it('handles empty events gracefully', async () => {
    await expect(playCombatDamageSmash([])).resolves.toBeUndefined();
  });
});
