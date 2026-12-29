// jsdom no mide nada: basta con que el observador exista
globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
