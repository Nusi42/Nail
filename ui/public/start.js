// @ts-check
/**
 * Loads the page again when one of the app's start-up scripts got lost.
 *
 * The browser fetches about two dozen modules at once. When one connection
 * fails (a short network drop; the operating system out of socket buffers),
 * the browser never asks for that module again and the window stays empty.
 * This plain script runs before them and reloads the page, a few times at
 * most. It is a file of its own because the page allows no inline scripts.
 */
(() => {
  const MAX_START_RELOADS = 3;
  const RELOAD_DELAY_MS = 500;
  const KEY = "nail-start-reloads";

  /** @param {Event} event */
  const isAppScript = (event) =>
    event.target instanceof HTMLScriptElement && event.target.type === "module";

  // `error` and `load` of an element do not bubble: listen while capturing, on
  // the document (a `load` never reaches the window).
  globalThis.document.addEventListener(
    "error",
    (event) => {
      if (!isAppScript(event)) return;
      try {
        const reloads = Number(sessionStorage.getItem(KEY));
        if (reloads >= MAX_START_RELOADS) return;
        sessionStorage.setItem(KEY, String(reloads + 1));
      } catch {
        // Without the counter the page could reload for ever.
        return;
      }
      setTimeout(() => {
        globalThis.location.reload();
      }, RELOAD_DELAY_MS);
    },
    true,
  );
  globalThis.document.addEventListener(
    "load",
    (event) => {
      if (!isAppScript(event)) return;
      try {
        sessionStorage.removeItem(KEY);
      } catch {
        // No storage: nothing was counted.
      }
    },
    true,
  );
})();
