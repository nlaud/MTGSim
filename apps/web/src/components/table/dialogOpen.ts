import { createContext } from 'react';

export const DialogOpenContext = createContext<() => void>(() => undefined);
