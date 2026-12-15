import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../src/index";
import "../src/details/index";
import type { HassEntity, HomeAssistant } from "../src/hass";
import { fakeHass } from "./fake-hass";

type Element$ = HTMLElement & { hass: HomeAssistant; overlay: boolean; setConfig(config: unknown): void; setActive(active: boolean): void; updateComplete: Promise<boolean> };

type Call = { domain: string; service: string; target: unknown };

const entities = [
  { id: "lock.front", state: "unlocked" },
  { id: "lock.back", state: "unlocked" },
  { id: "cover.garage", state: "closed", attributes: { device_class: "garage", supported_features: 3 } },
  { id: "scene.evening", state: "2026-12-02T00:00:00Z" },
  { id: "scene.morning", state: "2026-12-02T00:00:00Z" },
];

const make = (): { hass: HomeAssistant; calls: Call[] } => {
  const hass = fakeHass({ areas: [], entities });
  const calls: Call[] = [];
  hass.callService = (async (domain: string, service: string, _data: unknown, target: unknown) => {
    calls.push({ domain, service, target });
  }) as HomeAssistant["callService"];
  return { hass, calls };
};

const withState = (hass: HomeAssistant, id: string, state: string, attributes: Record<string, unknown> = {}): HomeAssistant => {
  const current = hass.states[id];
  const next: HassEntity = { ...current, state, attributes: { ...current.attributes, ...attributes } };
  return { ...hass, states: { ...hass.states, [id]: next } };
};

const mount = async (tag: string, config: Record<string, unknown>, hass: HomeAssistant, overlay = true): Promise<Element$> => {
  const element = document.createElement(tag) as Element$;
  element.overlay = overlay;
  element.setConfig(config);
  element.hass = hass;
  document.body.append(element);
  await element.updateComplete;
  return element;
};

const pointer = (type: string, init: PointerEventInit = {}) => new PointerEvent(type, { pointerId: 1, isPrimary: true, bubbles: true, composed: true, clientX: 20, clientY: 20, ...init });

const holdTarget = (element: Element$): HTMLElement => element.shadowRoot!.querySelector("[data-hold]") as HTMLElement;

const press = (target: HTMLElement, init: PointerEventInit = {}) => target.dispatchEvent(pointer("pointerdown", init));

const settleRender = async (element: Element$) => {
  await element.updateComplete;
  await Promise.resolve();
};

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

describe("a hold in a detail view", () => {
  it("sends the action it showed when the finger went down", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    press(holdTarget(lock));
    vi.advanceTimersByTime(1499);
    expect(calls).toEqual([]);
    vi.advanceTimersByTime(2);
    expect(calls).toEqual([{ domain: "lock", service: "lock", target: { entity_id: "lock.front" } }]);
  });

  it("does not turn Lock into Unlock when the state changes during the hold", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    const button = holdTarget(lock);
    expect(button.dataset.action).toBe("lock");
    press(button);
    vi.advanceTimersByTime(700);
    lock.hass = withState(hass, "lock.front", "locked");
    await settleRender(lock);
    expect(button.dataset.action).toBe("unlock");
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
    expect(button.hasAttribute("data-holding")).toBe(false);
  });

  it("does not turn Unlock into Lock when the state changes during the hold", async () => {
    const { hass, calls } = make();
    hass.states["lock.front"] = { ...hass.states["lock.front"], state: "locked" };
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    press(holdTarget(lock));
    vi.advanceTimersByTime(700);
    lock.hass = withState(hass, "lock.front", "unlocked");
    await settleRender(lock);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("is cancelled when the view is retargeted to another entity", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    press(holdTarget(lock));
    vi.advanceTimersByTime(700);
    lock.setConfig({ type: "custom:wallview-tile", entity: "lock.back" });
    await settleRender(lock);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("is cancelled when the view is deactivated or hidden", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    lock.setActive(true);
    press(holdTarget(lock));
    vi.advanceTimersByTime(700);
    lock.setActive(false);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("is cancelled when the view is removed", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    press(holdTarget(lock));
    vi.advanceTimersByTime(700);
    lock.remove();
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("is cancelled when the control becomes disabled", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    press(holdTarget(lock));
    vi.advanceTimersByTime(700);
    lock.hass = { ...hass, connected: false };
    await settleRender(lock);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("is cancelled by a second pointer", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    const button = holdTarget(lock);
    press(button);
    vi.advanceTimersByTime(700);
    button.dispatchEvent(pointer("pointerdown", { pointerId: 2, isPrimary: false }));
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("ignores the end of another pointer", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    const button = holdTarget(lock);
    press(button);
    vi.advanceTimersByTime(700);
    button.dispatchEvent(pointer("pointerup", { pointerId: 2, isPrimary: false }));
    vi.advanceTimersByTime(900);
    expect(calls.length).toBe(1);
  });

  it("is cancelled when the finger lifts or moves away", async () => {
    const { hass, calls } = make();
    const lock = await mount("wallview-lock-impl", { type: "custom:wallview-tile", entity: "lock.front" }, hass);
    const button = holdTarget(lock);
    press(button);
    vi.advanceTimersByTime(700);
    button.dispatchEvent(pointer("pointerup"));
    vi.advanceTimersByTime(2000);
    press(button);
    vi.advanceTimersByTime(700);
    button.dispatchEvent(pointer("pointermove", { clientX: 80 }));
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("holds a garage door only for the direction it showed", async () => {
    const { hass, calls } = make();
    const cover = await mount("wallview-cover-impl", { type: "custom:wallview-tile", entity: "cover.garage" }, hass);
    const open = cover.shadowRoot!.querySelector("[data-hold][data-action=open]") as HTMLElement;
    press(open);
    vi.advanceTimersByTime(700);
    cover.hass = withState(hass, "cover.garage", "unavailable");
    await settleRender(cover);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
    cover.hass = hass;
    await settleRender(cover);
    press(open);
    vi.advanceTimersByTime(1600);
    expect(calls).toEqual([{ domain: "cover", service: "open_cover", target: { entity_id: "cover.garage" } }]);
  });
});

describe("a held scene on Home", () => {
  const home = async (hass: HomeAssistant) => mount("wallview-home", { type: "custom:wallview-home", scenes: ["scene.evening", "scene.morning"], hold_scenes: ["scene.evening"] }, hass, false);

  const scene = (card: Element$, id: string) => [...card.shadowRoot!.querySelectorAll<HTMLElement>(".scene")].find((node) => node.dataset.press === `scene:${id}`)!;

  it("runs after the full hold", async () => {
    const { hass, calls } = make();
    const card = await home(hass);
    press(scene(card, "scene.evening"));
    vi.advanceTimersByTime(900);
    expect(calls).toEqual([]);
    vi.advanceTimersByTime(200);
    expect(calls).toEqual([{ domain: "scene", service: "turn_on", target: { entity_id: "scene.evening" } }]);
  });

  it("shows the hint and runs nothing when the finger lifts early", async () => {
    const { hass, calls } = make();
    const card = await home(hass);
    const node = scene(card, "scene.evening");
    press(node);
    vi.advanceTimersByTime(300);
    node.dispatchEvent(pointer("pointerup"));
    await settleRender(card);
    expect(node.querySelector("span")!.textContent).toBe("Hold");
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("does not run after the card is removed", async () => {
    const { hass, calls } = make();
    const card = await home(hass);
    press(scene(card, "scene.evening"));
    vi.advanceTimersByTime(500);
    card.remove();
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("does not run after the card is deactivated", async () => {
    const { hass, calls } = make();
    const card = await home(hass);
    card.setActive(true);
    press(scene(card, "scene.evening"));
    vi.advanceTimersByTime(500);
    card.setActive(false);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("does not run when the scene stops needing a hold or goes away", async () => {
    const { hass, calls } = make();
    const card = await home(hass);
    press(scene(card, "scene.evening"));
    vi.advanceTimersByTime(500);
    card.setConfig({ type: "custom:wallview-home", scenes: ["scene.morning"], hold_scenes: [] });
    await settleRender(card);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("does not run when the scene becomes unavailable", async () => {
    const { hass, calls } = make();
    const card = await home(hass);
    press(scene(card, "scene.evening"));
    vi.advanceTimersByTime(500);
    card.hass = withState(hass, "scene.evening", "unavailable");
    await settleRender(card);
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });
});
