import { createContext } from 'react';

export const CloseZoomOnDialogContext = createContext<() => void>(() => undefined);
