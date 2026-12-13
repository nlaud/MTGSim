import { useRef } from 'react';
import type { MouseEvent } from 'react';

export function useBackdropClickToClose(onClose: (() => void) | undefined) {
  const pressStartedOnBackdropRef = useRef(false);
  return {
    onMouseDown: (e: MouseEvent<HTMLElement>) => {
      pressStartedOnBackdropRef.current = e.target === e.currentTarget;
    },
    onClick: (e: MouseEvent<HTMLElement>) => {
      if (pressStartedOnBackdropRef.current && e.target === e.currentTarget) {
        onClose?.();
      }
    },
  };
}
