import '@testing-library/jest-dom/vitest';

// jsdom has no ResizeObserver and lays nothing out, so no element ever changes size.
if (!('ResizeObserver' in globalThis)) {
  globalThis.ResizeObserver = class {
    observe() {
      // Nothing to observe: no size ever changes.
    }
    unobserve() {
      // Nothing is observed.
    }
    disconnect() {
      // Nothing is observed.
    }
  };
}
