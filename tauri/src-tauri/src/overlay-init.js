(() => {
  delete window.__TAURI__;
  window.__TAURI_IIFE__ = undefined;
  const menuOrigins = ['https://idobata.pleasure-lab.workers.dev', 'http://localhost:5173'];
  if (!menuOrigins.includes(location.origin)) return;

  Object.defineProperty(window, 'overlayApp', {
    value: Object.freeze({
      setInteractive(_on) {},
      openMenu() {
        window.__TAURI_INTERNALS__.invoke('open_overlay_menu').catch(console.error);
      },
    }),
  });
})();
