declare const __WALLVIEW_VERSION__: string;

export const VERSION: string = typeof __WALLVIEW_VERSION__ === "string" ? __WALLVIEW_VERSION__ : "dev";

export const reloadOnce = (reason: string): boolean => {
  try {
    const key = `wallview-shell-reload:${VERSION}:${import.meta.url}`;
    if (sessionStorage.getItem(key) !== null) return false;
    sessionStorage.setItem(key, reason);
  } catch {
    return false;
  }
  history.replaceState(history.state, "", location.pathname + location.search);
  location.reload();
  return true;
};

export const loadFailed = (host: HTMLElement | ShadowRoot, chunk: "chunk" | "details" | "styles"): void => {
  if (chunk === "styles" || !reloadOnce(`${chunk}:${VERSION}`)) host.textContent = "WallView could not load. Reload the page.";
};
