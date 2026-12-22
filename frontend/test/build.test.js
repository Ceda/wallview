import { createHash } from "node:crypto";
import { mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { basename, join } from "node:path";
import { Window } from "happy-dom";
import { afterAll, afterEach, beforeAll, expect, test, vi } from "vitest";
import { fakeHass } from "./fake-hass";
import { buildDashboard, sharePropertyNames } from "../build.mjs";

vi.mock("node:fs", async importOriginal => {
  const fs = await importOriginal();
  return { ...fs, readFileSync: vi.fn(fs.readFileSync) };
});

const dir = mkdtempSync(join(process.cwd(), ".wallview-test-"));
const files = () => Object.fromEntries(readdirSync(dir).sort().map(file => [file, readFileSync(join(dir, file), "utf8")]));
const load = file => import(join(dir, file));
let assets;
let css;

beforeAll(async () => {
  await buildDashboard(dir);
  assets = files();
  css = Object.keys(assets).find(name => name.endsWith(".css"));
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

afterAll(() => {
  rmSync(dir, { recursive: true, force: true });
});

test("shares repeated property keys without renaming public fields or changing optional calls", () => {
  const source = 'const item = { actionName: "item.actionName" }; item.actionName(); item?.actionName(); item.actionName?.(); item.actionName = item["actionName"];';
  expect(sharePropertyNames("example.ts", source)).toBe(
    'const __wv_actionName = "actionName";\nconst item = { actionName: "item.actionName" }; item[__wv_actionName](); item?.[__wv_actionName](); item[__wv_actionName]?.(); item[__wv_actionName] = item["actionName"];',
  );
  const collision = "const __wv_actionName = 1; " + source;
  expect(sharePropertyNames("example.ts", collision)).toBe(collision);
});

test("shared keys preserve optional receivers, reassignment and string arguments", () => {
  const source = `
    const call = (item) => item?.actionName?.("actionName");
    const item = { actionName(value) { this.value = value; } };
    call(item);
    item.actionName = function () { return this.value === "actionName"; };
    export const result = [call(item), call(null), call({}), item.value];
  `;
  const shared = sharePropertyNames("example.ts", source);
  expect(shared.match(/"actionName"/g)).toHaveLength(1);
  return import("data:text/javascript," + encodeURIComponent(shared)).then(({ result }) => {
    expect(result).toEqual([true, undefined, undefined, "actionName"]);
  });
});

test("rebuilds the same hashed, local stylesheet and modules", async () => {
  await buildDashboard(dir);
  expect(files()).toEqual(assets);
  const digest = createHash("sha256").update(assets[css]).digest("hex").slice(0, 16);
  expect(css).toBe(`wallview-${digest}.css`);
  expect(assets[css]).toContain("--wv-font:");
  expect(assets[css]).not.toContain("${");
  expect(Object.entries(assets).filter(([file]) => file.endsWith(".js")).map(([, text]) => text).join("")).not.toContain("--wv-font:");
});

test("registration stays idle, then cards and panel wait for one stylesheet", async () => {
  const request = Promise.withResolvers();
  const fetch = vi.fn(() => request.promise);
  vi.stubGlobal("fetch", fetch);
  await load("wallview.js");
  expect(fetch).not.toHaveBeenCalled();

  fetch.mockResolvedValueOnce(new Response("<html>sign in</html>"));
  const broken = document.createElement("wallview-unsupported");
  broken.setConfig({ message: "recovered" });
  document.body.append(broken);
  await broken.updateComplete;
  expect(broken.shadowRoot.textContent).toContain("Reload the page");

  fetch.mockClear();
  const cards = ["first", "second"].map(message => {
    const card = document.createElement("wallview-unsupported");
    card.setConfig({ message });
    document.body.append(card);
    return card;
  });
  const panel = load(Object.keys(assets).find(file => file.startsWith("wallview-panel-")));
  await vi.waitFor(() => expect(fetch).toHaveBeenCalledTimes(1));
  expect(fetch.mock.calls[0][0].href).toBe(new URL(join(basename(dir), css), location.origin).href);
  expect(fetch.mock.calls[0][1].integrity).toBe("sha256-" + createHash("sha256").update(assets[css]).digest("base64"));
  expect(cards[0].shadowRoot.textContent).toContain("Loading");
  expect(customElements.get("wallview-panel-impl")).toBeUndefined();
  request.resolve(new Response(assets[css]));
  await Promise.all([panel, ...cards.map(card => card.updateComplete)]);
  await broken.updateComplete;
  expect(broken.shadowRoot.textContent).toContain("recovered");
  broken.remove();
  expect(cards[0].shadowRoot.textContent).toContain("first");
  expect(cards[1].shadowRoot.textContent).toContain("second");
  expect(cards[0].shadowRoot.adoptedStyleSheets).toHaveLength(2);
  expect(cards[0].shadowRoot.adoptedStyleSheets[1]).toBe(cards[1].shadowRoot.adoptedStyleSheets[1]);
  const impl = document.createElement("wallview-panel-impl");
  expect(impl.shadowRoot.querySelector("style").textContent).toContain(".pager{");
  await load(Object.keys(assets).find(file => file.startsWith("wallview-details-")));
  expect(customElements.get("wallview-lock-impl")).toBeDefined();
  expect(fetch).toHaveBeenCalledTimes(1);
  cards.forEach(card => card.remove());
});

test("same-length CSS-only edits invalidate the HA entry digest", async () => {
  const original = readFileSync.getMockImplementation();
  const output = mkdtempSync(join(process.cwd(), ".wallview-edit-"));
  try {
    await readFileSync.withImplementation((file, ...args) => {
      const text = original(file, ...args);
      return file === "src/cards/home.ts" ? text.replace(".actions button{width:44px", ".actions button{width:45px") : text;
    }, () => buildDashboard(output));
    const edited = readdirSync(output).find(file => file.endsWith(".css"));
    expect(edited).not.toBe(css);
    expect(readFileSync(join(output, edited), "utf8")).toHaveLength(assets[css].length);
    expect(readFileSync(join(output, "wallview.js"), "utf8")).not.toBe(assets["wallview.js"]);
  } finally {
    rmSync(output, { recursive: true, force: true });
  }
});

async function freshPage(fetch, reload = vi.fn()) {
  vi.resetModules();
  const page = new Window({ url: "http://localhost/" });
  for (const key of ["document", "customElements", "HTMLElement", "Document", "CSSStyleSheet", "ShadowRoot"]) vi.stubGlobal(key, page[key]);
  vi.stubGlobal("location", { href: page.location.href, origin: page.location.origin, reload, pathname: "/", search: "", toString: () => page.location.href });
  vi.stubGlobal("history", { replaceState: vi.fn() });
  vi.stubGlobal("crypto", {});
  vi.stubGlobal("fetch", fetch);
  await load("wallview.js");
  expect(fetch).not.toHaveBeenCalled();
  return page;
}

test("the emitted strategy and standalone tile work without loading the panel", async () => {
  const fetch = vi.fn().mockResolvedValue(new Response(assets[css]));
  const page = await freshPage(fetch);
  const hass = fakeHass({ areas: [["room", "Room"]], entities: [{ id: "light.lamp", area: "room" }] });
  hass.callService = vi.fn().mockResolvedValue(undefined);
  const dashboard = await customElements.get("ll-strategy-dashboard-wallview").generate({}, hass);
  expect(dashboard.views).toHaveLength(2);
  expect(fetch).not.toHaveBeenCalled();
  const tile = document.createElement("wallview-tile");
  tile.setConfig(dashboard.views[1].cards[0]);
  tile.hass = hass;
  document.body.append(tile);
  await tile.updateComplete;
  const target = tile.shadowRoot.querySelector("[data-press]");
  for (const type of ["pointerdown", "pointerup"]) {
    target.dispatchEvent(new page.PointerEvent(type, { bubbles: true, composed: true, isPrimary: true, pointerId: 1 }));
  }
  expect(hass.callService).toHaveBeenCalledWith("light", "turn_on", {}, { entity_id: "light.lamp" });
  expect(hass.callService.mock.contexts[0]).toBe(hass);
  expect(customElements.get("wallview-panel-impl")).toBeUndefined();
  tile.remove();
  await page.happyDOM.close();
});

async function mountLock() {
  const lock = document.createElement("wallview-lock");
  lock.setConfig({ entity: "lock.door" });
  lock.hass = { connected: true, entities: {}, devices: {}, areas: {}, states: { "lock.door": { entity_id: "lock.door", state: "locked", attributes: {} } } };
  document.body.append(lock);
  await vi.waitFor(() => expect(lock.firstElementChild).toBeTruthy());
  return lock.firstElementChild;
}

test.each(["characters", "bytes"])("preserving %s cannot expose unlock and the same lock recovers on retry", async mode => {
  const request = Promise.withResolvers();
  const fetch = vi.fn(() => request.promise);
  const page = await freshPage(fetch);
  const lock = await mountLock();
  const action = () => lock.shadowRoot.querySelector("button[data-action]");
  expect(action()).toBeNull();
  const damaged = assets[css].replace(mode === "bytes" ? /[ -~]/g : /[^\n]/g, " ");
  expect(damaged.length).toBe(assets[css].length);
  if (mode === "bytes") expect(Buffer.byteLength(damaged)).toBe(Buffer.byteLength(assets[css]));
  request.resolve(new Response(damaged));
  await lock.updateComplete;
  expect(action()).toBeNull();
  expect(lock.isUpdatePending).toBe(false);
  expect(lock.hasUpdated).toBe(false);
  expect(lock.shadowRoot.textContent).toContain("Reload");
  expect(location.reload).not.toHaveBeenCalled();
  fetch.mockResolvedValueOnce(new Response(assets[css]));
  lock.requestUpdate();
  await lock.updateComplete;
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(lock.shadowRoot.adoptedStyleSheets).toHaveLength(4);
  for (const sheet of lock.shadowRoot.adoptedStyleSheets) expect(sheet.cssRules.length).toBeGreaterThan(0);
  expect(action().dataset.action).toBe("unlock");
  expect(action().disabled).toBe(false);
  expect(lock.shadowRoot.textContent).not.toContain("Reload");
  await page.happyDOM.close();
});

test("a stalled body times out and late bytes cannot publish after retry exhaustion", async () => {
  const body = Promise.withResolvers();
  const fetch = vi.fn().mockResolvedValueOnce({ ok: true, arrayBuffer: () => body.promise }).mockResolvedValue(new Response(null, { status: 404 }));
  const page = await freshPage(fetch);
  await load(Object.keys(assets).find(file => file.startsWith("wallview-details-")));
  vi.useFakeTimers();
  const lock = document.createElement("wallview-lock-impl");
  lock.setConfig({ entity: "lock.door" });
  document.body.append(lock);
  await vi.advanceTimersByTimeAsync(10000);
  await lock.updateComplete;
  expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
  expect(lock.shadowRoot.textContent).toContain("Reload");
  lock.remove();
  document.body.append(lock);
  await lock.updateComplete;
  body.resolve(new TextEncoder().encode(assets[css]).buffer);
  for (let i = 0; i < 4; i++) {
    lock.requestUpdate();
    await lock.updateComplete;
  }
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(lock.hasUpdated).toBe(false);
  expect(lock.shadowRoot.textContent).toContain("Reload");
  expect(vi.getTimerCount()).toBe(0);
  vi.useRealTimers();
  await page.happyDOM.close();
});

test("a shared panel and card failure reloads only once across document loads", async () => {
  sessionStorage.clear();
  const reload = vi.fn();
  for (let i = 0; i < 2; i++) {
    const request = Promise.withResolvers();
    const fetch = vi.fn(() => request.promise);
    const page = await freshPage(fetch, reload);
    const panel = document.createElement("wallview-panel");
    const card = document.createElement("wallview-unsupported");
    document.body.append(panel);
    await vi.waitFor(() => expect(fetch).toHaveBeenCalledTimes(1));
    document.body.append(card);
    await Promise.resolve();
    expect(customElements.get("wallview-panel-impl")).toBeUndefined();
    request.resolve(new Response(null, { status: 404 }));
    await card.updateComplete;
    await vi.waitFor(() => i ? expect(panel.textContent).toContain("Reload") : expect(reload).toHaveBeenCalledTimes(1));
    expect(card.shadowRoot.textContent).toContain("Reload");
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(reload).toHaveBeenCalledTimes(1);
    await page.happyDOM.close();
  }
});

test("the lock waits through a stalled request and reconnects with Lit fallback styles", async () => {
  vi.stubGlobal("ShadyCSS", { nativeShadow: false });
  const fetch = vi.fn().mockReturnValueOnce(new Promise(() => {})).mockResolvedValueOnce(new Response(assets[css]));
  const page = await freshPage(fetch);
  await load(Object.keys(assets).find(file => file.startsWith("wallview-details-")));
  vi.useFakeTimers();
  const lock = await mountLock();
  await vi.advanceTimersByTimeAsync(10000);
  await lock.updateComplete;
  expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
  expect(lock.shadowRoot.querySelector("[data-action]")).toBeNull();
  expect(lock.shadowRoot.textContent).toContain("Reload");
  const host = lock.parentNode;
  host.remove();
  document.body.append(host);
  await lock.updateComplete;
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(lock.shadowRoot.querySelectorAll("style")).toHaveLength(4);
  expect(lock.shadowRoot.querySelector("[data-action]").dataset.action).toBe("unlock");
  vi.useRealTimers();
  await page.happyDOM.close();
});
