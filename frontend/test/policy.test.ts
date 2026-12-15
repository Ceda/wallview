import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../src/index";
import "../src/details/index";
import type { HomeAssistant } from "../src/hass";
import { generateDashboard } from "../src/strategy";
import { fakeHass } from "./fake-hass";

type Card = HTMLElement & { hass: HomeAssistant; setConfig(config: unknown): void; onTap(target: unknown): void; updateComplete: Promise<boolean> };
type Call = { domain: string; service: string; data: unknown; target: unknown };

const entities = [
  { id: "light.lamp", area: "study", state: "on" },
  { id: "light.desk", area: "study", state: "off" },
  { id: "cover.blinds", area: "study", state: "open", attributes: { device_class: "blind", supported_features: 15 } },
  { id: "cover.shutter", area: "study", state: "open", attributes: { device_class: "shutter", supported_features: 15 } },
  { id: "cover.garage", area: "study", state: "open", attributes: { device_class: "garage", supported_features: 15 } },
  { id: "cover.gate", area: "study", state: "closed", attributes: { device_class: "gate", supported_features: 15 } },
  { id: "scene.movie", area: "study", state: "2026-12-02T00:00:00Z" },
  { id: "scene.evening", state: "2026-12-02T00:00:00Z" },
  { id: "script.night", area: "study", state: "off" },
];

const make = (): { hass: HomeAssistant; calls: Call[] } => {
  const hass = fakeHass({ areas: [["study", "Study"]], entities });
  const calls: Call[] = [];
  hass.callService = (async (domain: string, service: string, data: unknown, target: unknown) => {
    calls.push({ domain, service, data, target });
  }) as HomeAssistant["callService"];
  return { hass, calls };
};

const mount = async (tag: string, config: Record<string, unknown>, hass: HomeAssistant): Promise<Card> => {
  const element = document.createElement(tag) as Card;
  element.setConfig({ type: `custom:${tag}`, ...config });
  element.hass = hass;
  document.body.append(element);
  await element.updateComplete;
  return element;
};

const pointer = (type: string, init: PointerEventInit = {}) => new PointerEvent(type, { pointerId: 1, isPrimary: true, bubbles: true, composed: true, clientX: 20, clientY: 20, ...init });

const tileOf = (card: Card) => card.shadowRoot!.querySelector(".tile") as HTMLElement;

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

describe("the strategy marks every card of a held target", () => {
  const cards = (hold_scenes: string[]) => {
    const { hass } = make();
    const dashboard = generateDashboard({ hold_scenes }, hass);
    return dashboard.views.flatMap((view) => view.cards);
  };

  it("sets hold on the room tile of a held scene or script and on no other", () => {
    const all = cards(["scene.movie", "script.night", "scene.evening"]);
    const held = all.filter((card) => card.hold).map((card) => card.entity);
    expect(held.sort()).toEqual(["scene.movie", "script.night"]);
    expect(all.find((card) => card.entity === "light.lamp")?.hold).toBeUndefined();
  });

  it("sets nothing when no scene needs a hold", () => {
    expect(cards([]).filter((card) => card.hold)).toEqual([]);
  });
});

describe("a held scene in a room tile", () => {
  it("does not run on a tap and shows the hint", async () => {
    const { hass, calls } = make();
    const tile = await mount("wallview-tile", { entity: "scene.movie", hold: true }, hass);
    const node = tileOf(tile);
    node.dispatchEvent(pointer("pointerdown"));
    vi.advanceTimersByTime(100);
    node.dispatchEvent(pointer("pointerup"));
    vi.advanceTimersByTime(100);
    await tile.updateComplete;
    expect(calls).toEqual([]);
    expect(tile.shadowRoot!.textContent).toContain("Hold");
  });

  it("runs after the full hold", async () => {
    const { hass, calls } = make();
    const tile = await mount("wallview-tile", { entity: "script.night", hold: true }, hass);
    tileOf(tile).dispatchEvent(pointer("pointerdown"));
    vi.advanceTimersByTime(900);
    expect(calls).toEqual([]);
    vi.advanceTimersByTime(200);
    expect(calls).toEqual([{ domain: "script", service: "turn_on", data: {}, target: { entity_id: "script.night" } }]);
    tileOf(tile).dispatchEvent(pointer("pointerup"));
    vi.advanceTimersByTime(100);
    expect(calls.length).toBe(1);
  });

  it("does not run when the tile is removed during the hold", async () => {
    const { hass, calls } = make();
    const tile = await mount("wallview-tile", { entity: "scene.movie", hold: true }, hass);
    tileOf(tile).dispatchEvent(pointer("pointerdown"));
    vi.advanceTimersByTime(500);
    tile.remove();
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("still runs on one tap when no hold is set", async () => {
    const { hass, calls } = make();
    const tile = await mount("wallview-tile", { entity: "scene.movie" }, hass);
    const node = tileOf(tile);
    node.dispatchEvent(pointer("pointerdown"));
    vi.advanceTimersByTime(50);
    node.dispatchEvent(pointer("pointerup"));
    vi.advanceTimersByTime(100);
    expect(calls).toEqual([{ domain: "scene", service: "turn_on", data: {}, target: { entity_id: "scene.movie" } }]);
  });
});

describe("a hand-built group", () => {
  it("leaves a garage door and a gate out of a blinds group", async () => {
    const { hass, calls } = make();
    const group = await mount("wallview-group", { entities: ["cover.blinds", "cover.garage", "cover.gate", "cover.shutter"] }, hass);
    group.onTap({ dataset: { press: "close" } });
    expect(calls).toEqual([{ domain: "cover", service: "close_cover", data: {}, target: { entity_id: ["cover.blinds", "cover.shutter"] } }]);
  });

  it("sends nothing when only door-like covers remain", async () => {
    const { hass, calls } = make();
    const group = await mount("wallview-group", { entities: ["cover.garage", "cover.gate"] }, hass);
    for (const press of ["open", "close", "stop"]) group.onTap({ dataset: { press } });
    expect(calls).toEqual([]);
  });

  it("rechecks the device class at the time of the call", async () => {
    const { hass, calls } = make();
    const group = await mount("wallview-group", { entities: ["cover.blinds", "cover.shutter"] }, hass);
    group.hass = { ...hass, states: { ...hass.states, "cover.shutter": { ...hass.states["cover.shutter"], attributes: { ...hass.states["cover.shutter"].attributes, device_class: "garage" } } } };
    await group.updateComplete;
    group.onTap({ dataset: { press: "open" } });
    expect(calls).toEqual([{ domain: "cover", service: "open_cover", data: {}, target: { entity_id: ["cover.blinds"] } }]);
  });

  it("calls only members of the first member's domain", async () => {
    const { hass, calls } = make();
    const group = await mount("wallview-group", { entities: ["light.desk", "scene.movie", "cover.garage", "script.night"] }, hass);
    group.onTap({ dataset: { press: "body" } });
    expect(calls).toEqual([{ domain: "light", service: "turn_on", data: {}, target: { entity_id: ["light.desk"] } }]);
  });

  it("refuses a group of scenes, which need a hold", () => {
    const group = document.createElement("wallview-group") as Card;
    expect(() => group.setConfig({ type: "custom:wallview-group", entities: ["scene.movie", "script.night"] })).toThrow();
  });
});

describe("the group list", () => {
  it("does not run a scene or open a garage door from a light row", async () => {
    const { hass, calls } = make();
    const list = (await mount("wallview-list-impl", { entity: "", entities: ["light.desk", "scene.movie", "cover.garage"] }, hass)) as Card & { onPress(action: string): void };
    list.onPress("row:scene.movie");
    list.onPress("row:cover.garage");
    expect(calls).toEqual([]);
  });
});
