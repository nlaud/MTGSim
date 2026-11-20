import { createContext } from 'react';

/**
 * The right end of the top bar, where a screen can put its own controls, such as the turn
 * and phase bar of the table. Null until the top bar has rendered.
 */
export const TopBarSlotContext = createContext<HTMLElement | null>(null);
