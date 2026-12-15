declare const __WALLVIEW_VERSION__: string;

export const VERSION: string = typeof __WALLVIEW_VERSION__ === "string" ? __WALLVIEW_VERSION__ : "dev";

export const reloadOnce = (reason: string): boolean => {
  try {
    if (sessionStorage.getItem("wallview-shell-reload") === reason) return false;
    sessionStorage.setItem("wallview-shell-reload", reason);
  } catch {
    return false;
  }
  history.replaceState(history.state, "", location.pathname + location.search);
  location.reload();
  return true;
};

export const loadFailed = (host: HTMLElement, chunk: "chunk" | "details"): void => {
  if (!reloadOnce(`${chunk}:${VERSION}`)) host.textContent = "WallView could not load. Reload the page.";
};
