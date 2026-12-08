import { createContext } from 'react';

/**
 * Called when a dialog opens over the table. The table closes the enlarged card then: the
 * pointer may never leave the card under it, so the card would stay open behind the dialog.
 */
export const DialogOpenContext = createContext<() => void>(() => undefined);
