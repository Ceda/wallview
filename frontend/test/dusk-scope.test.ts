import { afterEach, expect, it, vi } from "vitest";
import "../src/index";
import "../src/panel";
import type { HomeAssistant } from "../src/hass";
import type { WallViewPanel } from "../src/panel";
import { generateDashboard } from "../src/strategy";
import { fakeHass } from "./fake-hass";

const rooms = Array.from({ length: 9 }, (_, i) => "room" + (i + 1));
const roomLights = ["light.room4", "light.desk", "light.floor"];
const on = ["light.room2", ...roomLights];
const all = [...rooms.map(area => "light." + area), "light.desk", "light.floor"];

function moveLamp(hass: HomeAssistant) {
  return { ...hass, devices: { ...hass.devices, lamp: { ...hass.devices.lamp, area_id: "private" } } };
}

afterEach(() => {
  document.body.replaceChildren();
  history.replaceState(null, "", "/");
});

function touch(target: Element, type: string) {
  target.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, isPrimary: true, pointerId: 1 }));
}

function tap(target: Element) {
  touch(target, "pointerdown");
  touch(target, "pointerup");
}

async function mount(role: "central" | "room" | "mixed" = "central", config?: object) {
  const hass = fakeHass({
    areas: [...rooms, "private"].map(area => [area, area]),
    devices: [
      { id: "panel", manufacturer: "WallView", area: "room4" },
      { id: "lamp", area: "room4" },
    ],
    entities: [
      ...rooms.map(area => ({ id: "light." + area, area, state: on.includes("light." + area) ? "on" : "off" })),
      { id: "light.desk", area: "room4", state: "on" },
      { id: "light.floor", device: "lamp", state: "on" },
      { id: "light.group", area: "room4", state: "on", attributes: { entity_id: roomLights } },
      { id: "light.private", area: "private", state: "on" },
      { id: "light.unassigned", state: "on" },
      { id: "light.hidden", area: "room4", hidden: true, state: "on" },
      { id: "light.diagnostic", area: "room4", category: "diagnostic", state: "on" },
      { id: "light.display", device: "panel", state: "on" },
      { id: "cover.blind", area: "room4", attributes: { device_class: "blind" } },
      { id: "cover.gate", area: "room4", state: "open", name: "Driveway", attributes: { device_class: "gate" } },
      { id: "climate.zone", area: "room4" },
      { id: "switch.fan", area: "room4" },
      { id: "switch.radio", area: "room4" },
      { id: "binary_sensor.window", device: "lamp", state: "on", name: "Window", attributes: { device_class: "window" } },
      { id: "binary_sensor.door", device: "lamp", area: "private", state: "on", name: "Door", attributes: { device_class: "door" } },
      { id: "lock.private", area: "private", state: "unlocked", name: "Lock" },
      { id: "cover.private_gate", area: "private", state: "open", name: "Gate", attributes: { device_class: "gate" } },
      { id: "cover.private", area: "private" },
      { id: "climate.private", area: "private" },
    ],
  });
  const call = vi.fn(async (..._args: unknown[]) => {});
  hass.callService = call;
  hass.connection.sendMessagePromise = async () => (typeof config === "function" ? config(hass) : config ?? {
    strategy: {
      type: "custom:wallview", hidden_areas: ["private"], tiles_per_page: 4,
      rest_page: role === "room" ? "panel" : "home",
    },
  }) as never;
  history.replaceState(null, "", role === "central" ? "/wallview" : "/wallview?panel=panel");
  const panel = document.createElement("wallview-panel-impl") as WallViewPanel;
  panel.panel = { component_name: "custom", url_path: "wallview", config: { version: "test", dashboard: "dashboard-test" } };
  panel.hass = hass;
  document.body.append(panel);
  const root = panel.shadowRoot!;
  await vi.waitFor(() => expect(root.querySelector(".page")).toBeTruthy());
  const pages = [...root.querySelectorAll<HTMLElement>(".page")];
  const home = root.querySelector("wallview-home")?.shadowRoot;
  const lights = pages[1];
  async function overlay(kind: string) {
    return vi.waitFor(() => {
      const body = root.querySelector(`.ov.open wallview-${kind}-impl`)?.shadowRoot;
      expect(body?.querySelector("[data-press]")).toBeTruthy();
      return body!;
    });
  }
  return { panel, hass, call, pages, home, lights, overlay };
}

it.each(["central", "room", "mixed"] as const)("keeps nine rooms and the correct resting page on a %s panel", async role => {
  const { panel, pages, lights, overlay, call } = await mount(role);
  expect(panel.hasAttribute("on-home")).toBe(role !== "room");
  expect(pages.slice(1, 4).map(page => page.querySelector(".house")?.textContent)).toEqual([
    "Whole house · 11", "Whole house · 1", "Whole house · 1",
  ]);
  const titles = pages.slice(4).map(page => page.querySelector("[data-index-open]")?.textContent);
  expect(titles).toEqual(role === "central"
    ? [...rooms.slice(0, 3), "room4", ...rooms.slice(3)]
    : ["room4", "room4", ...rooms.filter(area => area !== "room4")]);
  expect([...lights.querySelectorAll(".rooms span")].map(el => el.textContent).sort()).toEqual(rooms);
  panel.dispatchEvent(new CustomEvent("wallview-index"));
  const index = await overlay("rooms");
  expect(index.querySelector(".cur .n")?.textContent).toBe(role === "room" ? "room4" : "Home");
  expect([...index.querySelectorAll(".room .n")].map(el => el.textContent).sort()).toEqual(["Home", ...rooms]);
  expect(call).not.toHaveBeenCalled();
});

it("keeps live counts in place until re-entry, then ranks lit rooms by recency", async () => {
  const { panel, hass, lights, call } = await mount();
  panel.jump(1);
  const order = () => [...lights.querySelectorAll(".rooms span")].map(el => el.textContent);
  const initial = order();
  expect(initial.slice(0, 2)).toEqual(["room2", "room4"]);
  panel.hass = { ...hass, states: { ...hass.states,
    "light.room2": { ...hass.states["light.room2"], state: "off" },
    "light.room9": { ...hass.states["light.room9"], state: "on", last_changed: "2026-12-03T00:00:00Z" },
  } };
  await vi.waitFor(() => {
    const badges = [...lights.querySelectorAll(".rooms b")].map(b => [b.parentElement!.querySelector("span")?.textContent, b.textContent]);
    expect(badges).toEqual([["room4", "3"], ["room9", "1"]]);
  });
  expect(order()).toEqual(initial);
  panel.jump(0);
  panel.jump(1);
  expect(order()).toEqual(["room9", "room4", ...rooms.filter(area => !["room9", "room4"].includes(area))]);
  expect(call).not.toHaveBeenCalled();
});

it("isolates grouped room controls from the whole house when reusing the list", async () => {
  const { panel, lights, overlay, call } = await mount();
  panel.jump(1);
  const rows = (list: ShadowRoot) => [...list.querySelectorAll<HTMLElement>('[data-press^="row:"]')].map(row => row.dataset.press!.slice(4)).sort();
  lights.querySelector<HTMLButtonElement>(".house")!.click();
  expect(rows(await overlay("list"))).toEqual([...all].sort());
  panel.dispatchEvent(new CustomEvent("wallview-close"));
  const room = [...lights.querySelectorAll<HTMLButtonElement>(".rooms button")].find(b => b.querySelector("span")?.textContent === "room4")!;
  room.click();
  const list = await overlay("list");
  expect(rows(list)).toEqual([...roomLights].sort());
  tap(list.querySelector("[data-press=all-off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: roomLights }]]);
});

it("counts and switches off exactly the visible lit members on Home", async () => {
  const { home, call } = await mount();
  expect(home!.querySelector(".num")?.textContent).toBe("4");
  tap(home!.querySelector("[data-press=off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: on }]]);
});

it("excludes a light moved into a hidden area before Home off is released", async () => {
  const { home, panel, hass, call } = await mount();
  const off = home!.querySelector("[data-press=off]")!;
  touch(off, "pointerdown");
  panel.hass = moveLamp(hass);
  touch(off, "pointerup");
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: on.filter(id => id !== "light.floor") }]]);
});

it.each(["Home", "list"])("drops a %s press when HA disconnects before release", async surface => {
  const { panel, hass, home, lights, overlay, call } = await mount();
  let button = home!.querySelector("[data-press=off]")!;
  if (surface === "list") {
    panel.jump(1);
    lights.querySelector<HTMLButtonElement>(".house")!.click();
    button = (await overlay("list")).querySelector("[data-press=all-off]")!;
  }
  touch(button, "pointerdown");
  panel.hass = { ...hass, connected: false };
  touch(button, "pointerup");
  tap(button);
  expect(panel.hasAttribute("offline")).toBe(true);
  expect(call).not.toHaveBeenCalled();
});

it("preserves manual view and card visibility without injecting strategy directories", async () => {
  const tile = { type: "custom:wallview-tile", entity: "light.room4" };
  const { pages, panel, hass, call } = await mount("mixed", { views: [
    { title: "Hidden", visible: false, cards: [tile] },
    { title: "Restricted", visible: [{ user: "another" }], cards: [tile] },
    { title: "Shared", cards: [{ ...tile, visibility: [{ condition: "state", entity: "switch.radio", state: "on" }] }] },
  ] });
  expect(pages).toHaveLength(1);
  expect(pages[0].querySelector("[data-index-open]")?.textContent).toBe("Shared");
  const slot = pages[0].querySelector<HTMLElement>(".slot")!;
  expect(slot.hidden).toBe(true);
  panel.hass = { ...hass, states: { ...hass.states, "switch.radio": { ...hass.states["switch.radio"], state: "on" } } };
  expect(slot.hidden).toBe(false);
  expect(call).not.toHaveBeenCalled();
});

it("shows the same scoped totals in the room index as on Home and the lights page", async () => {
  const { panel, overlay } = await mount();
  panel.dispatchEvent(new CustomEvent("wallview-index"));
  const index = await overlay("rooms");
  expect([...index.querySelectorAll(".room")].map(room => [
    room.querySelector(".n")?.textContent, Number(room.querySelector(".c")?.textContent ?? 0),
  ])).toEqual([["Home", 4], ...rooms.map(area => [area, area === "room4" ? 3 : area === "room2" ? 1 : 0])]);
});

it("never targets a light that left the room while its list was open", async () => {
  const { panel, hass, lights, overlay, call } = await mount();
  panel.jump(1);
  const room = [...lights.querySelectorAll<HTMLButtonElement>(".rooms button")].find(b => b.querySelector("span")?.textContent === "room4")!;
  room.click();
  const list = await overlay("list");
  panel.hass = moveLamp(hass);
  tap(list.querySelector("[data-press=all-off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.room4", "light.desk"] }]]);
});

it.each(["generated", "saved"])("rechecks the room assignment before restoring %s Home lights with Undo", async kind => {
  const { home, hass, panel, call } = await mount("central", kind === "saved"
    ? (source: HomeAssistant) => generateDashboard({ hidden_areas: ["private"] }, source)
    : undefined);
  tap(home!.querySelector("[data-press=off]")!);
  const states = { ...hass.states };
  for (const id of on) states[id] = { ...states[id], state: "off" };
  panel.hass = { ...hass, states };
  const undo = await vi.waitFor(() => {
    const button = home!.querySelector<HTMLButtonElement>("[data-press=undo]");
    expect(button?.disabled).toBe(false);
    return button!;
  }, { timeout: 2000 });
  panel.hass = moveLamp(panel.hass);
  tap(undo);
  expect(call.mock.calls).toEqual([
    ["light", "turn_off", {}, { entity_id: on }],
    ["light", "turn_on", {}, { entity_id: on.filter(id => id !== "light.floor") }],
  ]);
});

it("arms Undo when its timer fires a millisecond before the wall clock reaches the arming time", async () => {
  const { home, hass, panel } = await mount();
  const real = Date.now.bind(Date);
  let clock: number | undefined;
  const now = vi.spyOn(Date, "now").mockImplementation(() => clock ?? real());
  try {
    clock = real();
    tap(home!.querySelector("[data-press=off]")!);
    clock += 599;
    const states = { ...hass.states };
    for (const id of on) states[id] = { ...states[id], state: "off" };
    panel.hass = { ...hass, states };
    await new Promise(resolve => setTimeout(resolve, 700));
    clock += 200;
    await new Promise(resolve => setTimeout(resolve, 50));
    expect(home!.querySelector<HTMLButtonElement>("[data-press=undo]")?.disabled).toBe(false);
  } finally {
    now.mockRestore();
  }
});

it("rechecks every displayed light against the latest registry and sends through the current HA instance", async () => {
  const { home, panel, hass, call } = await mount();
  const off = home!.querySelector("[data-press=off]")!;
  touch(off, "pointerdown");
  const latest = vi.fn(async (..._args: unknown[]) => {});
  panel.hass = {
    ...hass, callService: latest,
    devices: { ...hass.devices, lamp: { ...hass.devices.lamp, area_id: "room2" } },
    entities: { ...hass.entities, "light.desk": { ...hass.entities["light.desk"], hidden: true } },
    states: { ...hass.states, "light.room4": { ...hass.states["light.room4"], attributes: { entity_id: ["light.private"] } } },
  };
  touch(off, "pointerup");
  expect(call).not.toHaveBeenCalled();
  expect(latest.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.room2"] }]]);
});

it("rejects a stale row press and an empty All off after every light leaves the displayed room", async () => {
  const { panel, hass, lights, overlay, call } = await mount();
  panel.jump(1);
  const room = [...lights.querySelectorAll<HTMLButtonElement>(".rooms button")].find(b => b.querySelector("span")?.textContent === "room4")!;
  room.click();
  const list = await overlay("list");
  const row = list.querySelector('[data-press="row:light.floor"]')!;
  touch(row, "pointerdown");
  panel.hass = { ...hass, devices: { ...hass.devices, lamp: { ...hass.devices.lamp, area_id: "room2" } } };
  touch(row, "pointerup");
  const areas = { ...hass.areas };
  delete areas.room4;
  panel.hass = { ...hass, areas };
  tap(list.querySelector("[data-press=all-off]")!);
  expect(call).not.toHaveBeenCalled();
});

it("excludes hidden openings using entity overrides and live device areas", async () => {
  const { home, panel, hass } = await mount();
  expect(home!.querySelector(".tx .warn")?.textContent).toBe("Driveway, Window");
  panel.hass = moveLamp(hass);
  await vi.waitFor(() => expect(home!.querySelector(".tx .warn")?.textContent).toBe("Driveway"));
});

it("limits a saved strategy Home to visible tiles and group members through release", async () => {
  const { home, panel, hass, call, pages } = await mount("central", (source: HomeAssistant) => {
    const saved = generateDashboard({ hidden_areas: ["private"], tiles_per_page: 4 }, source);
    const room = saved.views.find(view => view.area === "room4")!;
    const group = room.cards.find(card => card.kind === "other_lights")!;
    group.visibility = [{ condition: "state", entity: "switch.radio", state: "off" }];
    room.cards = room.cards.filter(card => card.entity !== "light.room4");
    Object.assign(saved.views.find(view => view.area === "room2")!, { visible: [{ user: "another" }] });
    saved.views[0].cards.push({ type: "custom:wallview-tile", entity: "switch.radio" });
    return saved;
  });
  expect(pages[0].querySelectorAll(".slot")).toHaveLength(2);
  expect(home!.querySelector(".tx .warn")?.textContent).toBe("Driveway");
  expect(panel.shadowRoot!.querySelector(".directory")).toBeNull();
  expect(home!.querySelector(".num")?.textContent).toBe("2");
  const off = home!.querySelector("[data-press=off]")!;
  touch(off, "pointerdown");
  panel.hass = { ...hass, states: { ...hass.states, "switch.radio": { ...hass.states["switch.radio"], state: "on" } } };
  touch(off, "pointerup");
  expect(call).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(home!.querySelector(".num")).toBeNull());
  panel.hass = hass;
  await vi.waitFor(() => expect(home!.querySelector(".num")?.textContent).toBe("2"));
  panel.hass = { ...hass, devices: { ...hass.devices, lamp: { ...hass.devices.lamp, area_id: "room2" } } };
  tap(home!.querySelector("[data-press=off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.desk"] }]]);
});

it("keeps an empty saved scope empty after deleting every room", async () => {
  const { home } = await mount("central", (source: HomeAssistant) => {
    const saved = generateDashboard({}, source);
    saved.views.splice(1);
    return saved;
  });
  expect(home!.querySelector("[data-press=off]")).toBeNull();
  expect(home!.querySelector(".tx .warn")).toBeNull();
});

it.each(["home", "custom"])("preserves an ordinary Home card's configured light selection at %s", async path => {
  const { home, call } = await mount("central", { wallview: path === "custom" ? { return_home_after: 60 } : undefined, views: [
    { type: "custom:wallview-view", path, cards: [{ type: "custom:wallview-home", lightScope: ["light.unassigned"] }] },
  ] });
  tap(home!.querySelector("[data-press=off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.unassigned"] }]]);
});

function savedRooms(hass: HomeAssistant) {
  return generateDashboard({ hidden_areas: ["private"], tiles_per_page: 4 }, hass);
}

it.each(["rename", "remove", "legacy"])("keeps a saved Home scoped after a path edit (%s)", async edit => {
  const { home, call } = await mount("central", (source: HomeAssistant) => {
    const saved = savedRooms(source);
    const view = saved.views[0];
    Object.assign(saved.views.find(v => v.area === "room2")!, { visible: false });
    if (edit === "remove") {
      Reflect.deleteProperty(view, "path");
      Reflect.deleteProperty(view, "type");
      Reflect.deleteProperty(saved, "wallview");
    } else view.path = "welcome";
    if (edit === "legacy") delete view.cards[0].generated;
    return saved;
  });
  expect(home!.querySelector(".tx .warn")?.textContent).toBe("Driveway");
  tap(home!.querySelector("[data-press=off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: roomLights }]]);
});

const radio = (state: string) => [{ condition: "state", entity: "switch.radio", state }];
const radioOn = (hass: HomeAssistant) => ({ ...hass, states: { ...hass.states, "switch.radio": { ...hass.states["switch.radio"], state: "on" } } });

it.each(["expand", "hide"])("limits Off to the original visible lights when conditions change (%s)", async change => {
  const { panel, home, hass, call } = await mount("central", (source: HomeAssistant) => {
    const saved = savedRooms(source);
    saved.views.find(view => view.area === "room2")!.cards[0].visibility = radio("on");
    if (change === "hide") saved.views[0].cards[0].visibility = radio("off");
    return saved;
  });
  expect(home!.querySelector(".num")?.textContent).toBe("3");
  const button = home!.querySelector("[data-press=off]")!;
  touch(button, "pointerdown");
  panel.hass = radioOn(hass);
  await vi.waitFor(() => expect(home!.querySelector(".num")?.textContent).toBe("4"));
  touch(button, "pointerup");
  expect(call.mock.calls).toEqual(change === "hide" ? [] : [["light", "turn_off", {}, { entity_id: roomLights }]]);
});

async function roomGroup(kind: string) {
  const result = await mount("central", kind === "generated" ? undefined : (source: HomeAssistant) => {
    const saved = savedRooms(source);
    const group = saved.views.flatMap(v => v.cards).find(c => c.kind === "other_lights")!;
    if (kind === "legacy") {
      delete group.room;
      delete saved.views[0].cards[0].generated;
    }
    if (kind === "manual") {
      delete group.room;
      group.entities = ["light.desk", "light.unassigned"];
    }
    return saved;
  });
  const { pages, panel, hass } = result;
  const page = pages.findIndex(page => page.querySelector("wallview-group"));
  panel.jump(page);
  const group = pages[page].querySelector("wallview-group")!.shadowRoot!;
  const states = { ...hass.states };
  for (const id of ["light.desk", "light.floor"]) states[id] = { ...states[id], attributes: { supported_color_modes: ["brightness"] } };
  panel.hass = { ...hass, states };
  await vi.waitFor(() => expect(group.querySelector("[data-press=body]")).toBeTruthy());
  return { ...result, group };
}

it.each(["generated", "saved", "legacy"])("requires a fresh %s group press after a registry move", async kind => {
  const { panel, group, call } = await roomGroup(kind);
  const latest = vi.fn(async (..._args: unknown[]) => {});
  const body = group.querySelector("[data-press=body]")!;
  touch(body, "pointerdown");
  panel.hass = { ...moveLamp(panel.hass!), callService: latest };
  touch(body, "pointerup");
  expect(latest).not.toHaveBeenCalled();
  tap(body);
  expect(call).not.toHaveBeenCalled();
  expect(latest.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.desk"] }]]);
});

it.each(["generated", "saved", "legacy"])("cancels stale %s group list buttons and drags until a new press", async kind => {
  const { panel, group, overlay, call } = await roomGroup(kind);
  tap(group.querySelector("[data-press=more]")!);
  const list = await overlay("list");
  const original = panel.hass!;
  const off = list.querySelector("[data-press=all-off]")!;
  touch(off, "pointerdown");
  panel.hass = moveLamp(original);
  touch(off, "pointerup");
  expect(call).not.toHaveBeenCalled();
  panel.hass = original;
  await vi.waitFor(() => expect(list.querySelector(".read")?.textContent).toContain("2"));
  const slider = list.querySelector<HTMLElement>('[role="slider"]')!;
  slider.getBoundingClientRect = () => new DOMRect(-50, 0, 100, 20);
  touch(slider, "pointerdown");
  panel.hass = moveLamp(original);
  touch(slider, "pointerup");
  expect(call).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(list.querySelector(".read")?.textContent).toContain("1"));
  tap(list.querySelector("[data-press=all-off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.desk"] }]]);
});

it("keeps a manual cross-room group explicit inside an edited dashboard", async () => {
  const { group, overlay, call } = await roomGroup("manual");
  tap(group.querySelector("[data-press=more]")!);
  tap((await overlay("list")).querySelector("[data-press=all-off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.desk", "light.unassigned"] }]]);
});

it("does not retarget a held row when the next member replaces it", async () => {
  const { panel, group, overlay, call } = await roomGroup("saved");
  tap(group.querySelector("[data-press=more]")!);
  const list = await overlay("list");
  const row = list.querySelector('[data-press="row:light.desk"]')!;
  touch(row, "pointerdown");
  const h = panel.hass!;
  panel.hass = { ...h, entities: { ...h.entities, "light.desk": { ...h.entities["light.desk"], hidden: true } } };
  await vi.waitFor(() => expect(list.querySelector('[data-press="row:light.desk"]')).toBeNull());
  touch(row, "pointerup");
  expect(call).not.toHaveBeenCalled();
  tap(list.querySelector('[data-press="row:light.floor"]')!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: "light.floor" }]]);
});

it("sends a fresh saved group drag only to remaining eligible members", async () => {
  const { panel, group, overlay, call } = await roomGroup("saved");
  tap(group.querySelector("[data-press=more]")!);
  const list = await overlay("list");
  panel.hass = moveLamp(panel.hass!);
  await vi.waitFor(() => expect(list.querySelector(".read")?.textContent).toContain("1"));
  const slider = list.querySelector<HTMLElement>('[role="slider"]')!;
  slider.getBoundingClientRect = () => new DOMRect(-50, 0, 100, 20);
  tap(slider);
  expect(call.mock.calls).toEqual([["light", "turn_on", { brightness_pct: 50 }, { entity_id: ["light.desk"] }]]);
});

it("respects an explicit manual Home selection alongside saved strategy settings", async () => {
  const { home, call } = await mount("central", (source: HomeAssistant) => {
    const saved = savedRooms(source);
    saved.views[0].cards[0] = { type: "custom:wallview-home", scenes: [], lightScope: ["light.unassigned"] };
    return saved;
  });
  tap(home!.querySelector("[data-press=off]")!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: ["light.unassigned"] }]]);
});

it.each(["light.desk", "cover.gate"])("routes mixed group rows by their own domain with %s first", async first => {
  const members = [first, first === "light.desk" ? "cover.gate" : "light.desk", "lock.private"];
  const { pages, call, overlay, panel } = await mount("central", { views: [{ cards: [
    { type: "custom:wallview-group", entities: members, allow_locks: true },
  ] }] });
  tap(pages[0].querySelector("wallview-group")!.shadowRoot!.querySelector("[data-press=body]")!);
  const list = await overlay("list");
  tap(list.querySelector('[data-press="row:lock.private"]')!);
  expect(panel.shadowRoot!.querySelector(".ov.open wallview-lock-impl")).toBeNull();
  tap(list.querySelector('[data-press="row:cover.gate"]')!);
  expect((await overlay("cover")).querySelector("[data-hold]")).toBeTruthy();
  expect(call).not.toHaveBeenCalled();
  panel.dispatchEvent(new CustomEvent("wallview-close"));
  tap(list.querySelector('[data-press="row:light.desk"]')!);
  expect(call.mock.calls).toEqual([["light", "turn_off", {}, { entity_id: "light.desk" }]]);
});

it.each([true, false, "true"])("limits mixed lock rows to the authorized hold editor with allow_locks=%s", async allow_locks => {
  const { panel, overlay, call } = await mount("central", () => ({ strategy: { type: "custom:wallview", allow_locks } }));
  panel.dispatchEvent(new CustomEvent("wallview-details", { cancelable: true, detail: { config: {
    type: "custom:wallview-group", entities: ["light.private", "lock.private"],
  } } }));
  const list = await overlay("list");
  const row = list.querySelector('[data-press="row:lock.private"]');
  if (allow_locks === true) {
    tap(row!);
    expect((await overlay("lock")).querySelector("[data-hold]")).toBeTruthy();
  } else expect(row).toBeNull();
  expect(call).not.toHaveBeenCalled();
});

it("does not open a mixed lock row when a code becomes required during a press", async () => {
  const { panel, overlay, call, hass } = await mount("central", { strategy: { type: "custom:wallview", allow_locks: true } });
  panel.dispatchEvent(new CustomEvent("wallview-details", { cancelable: true, detail: { config: {
    type: "custom:wallview-group", entities: ["light.private", "lock.private"],
  } } }));
  const row = (await overlay("list")).querySelector('[data-press="row:lock.private"]')!;
  const opened = vi.fn();
  panel.addEventListener("wallview-details", opened);
  touch(row, "pointerdown");
  panel.hass = { ...hass, states: { ...hass.states, "lock.private": { ...hass.states["lock.private"], attributes: { code_format: "number" } } } };
  touch(row, "pointerup");
  expect(opened).not.toHaveBeenCalled();
  expect(call).not.toHaveBeenCalled();
});
