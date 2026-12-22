import { afterEach, expect, it, vi } from "vitest";
import "../src/details/index";
import type { WallViewListDetail } from "../src/details/list";
import { fakeHass, type FakeEntity } from "./fake-hass";

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
});

async function mount(entities: FakeEntity[], language = "en") {
  vi.useFakeTimers();
  const hass = fakeHass({ areas: [], entities, language });
  const call = vi.fn(async (..._args: unknown[]) => {});
  hass.callService = call;
  const list = document.createElement("wallview-list-impl") as WallViewListDetail;
  list.hass = hass;
  list.setConfig({ entity: entities[0].id, entities: entities.map(e => e.id) });
  document.body.append(list);
  await list.updateComplete;
  const button = (key: string) => list.shadowRoot!.querySelector<HTMLElement>(`[data-press="${key}"]`);
  const touch = (element: HTMLElement, type: string) => element.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, isPrimary: true, pointerId: 1 }));
  const tap = (key: string) => {
    const element = button(key)!;
    touch(element, "pointerdown");
    touch(element, "pointerup");
  };
  const slider = () => list.shadowRoot!.querySelector<HTMLElement>('[role="slider"]')!;
  const point = (type: string, clientX: number, clientY = 100) => {
    const element = slider();
    element.getBoundingClientRect = () => new DOMRect(30, 50, 200, 200);
    const target = type === "pointerdown" ? element.querySelector(".grip") ?? element : element;
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, isPrimary: true, pointerId: 1, clientX, clientY }));
  };
  return { list, call, hass, button, touch, tap, slider, point };
}

const lights = [
  { id: "light.rgb", attributes: { supported_color_modes: ["rgb"] } },
  { id: "light.dim", state: "on", attributes: { supported_color_modes: ["brightness"] } },
  { id: "light.plain", attributes: { supported_color_modes: ["onoff"] } },
  { id: "light.unknown", state: "unknown" },
  { id: "light.gone", state: "unavailable" },
  { id: "switch.other" },
];

it("sends explicit power and presets only to eligible listed lights", async () => {
  const { call, list, hass, button, tap } = await mount(lights, "cs");
  hass.states["light.outside"] = { ...hass.states["light.rgb"], entity_id: "light.outside" };
  expect(button("all-on")!.textContent).toContain("Rozsvítit");
  tap("all-on");
  expect(call).toHaveBeenLastCalledWith("light", "turn_on", {}, { entity_id: ["light.rgb", "light.plain"] });
  await list.updateComplete;
  tap("all-off");
  expect(call).toHaveBeenLastCalledWith("light", "turn_off", {}, { entity_id: ["light.rgb", "light.dim", "light.plain"] });
  tap("brightness:50");
  expect(call).toHaveBeenLastCalledWith("light", "turn_on", { brightness_pct: 50 }, { entity_id: ["light.rgb", "light.dim"] });
  tap("colour:210");
  expect(call).toHaveBeenLastCalledWith("light", "turn_on", { hs_color: [210, 100] }, { entity_id: ["light.rgb"] });
  expect(button("row:light.rgb")).toBeTruthy();
});

it("checks cover class and features separately for movement and stop", async () => {
  const { tap, call, button } = await mount(["blind", "shade", "garage", "door", "gate"].map((device_class, i) => ({
    id: "cover." + device_class, state: "open", attributes: { device_class, supported_features: [4, 8, 15, 15, 15][i] },
  })), "fr");
  expect(button("stop")!.textContent).toContain("Arrêt");
  tap("position:50");
  tap("stop");
  expect(call.mock.calls).toEqual([
    ["cover", "set_cover_position", { position: 50 }, { entity_id: ["cover.blind"] }],
    ["cover", "stop_cover", {}, { entity_id: ["cover.shade"] }],
  ]);
});

it("intersects active thermostat grids and hides incompatible presets", async () => {
  const { point, call, hass, list, slider, button } = await mount([
    {}, { temperature: null }, { supported_features: 2 }, { max_temp: 21 }, { min_temp: 17, target_temp_step: 2 }, {}, {},
  ].map((attributes, i) => ({
    id: "climate." + i, state: i === 5 ? "off" : i === 6 ? "unknown" : "heat", attributes: { temperature: 18, ...attributes },
  })));
  expect(button("temperature:20")).toBeNull();
  expect(slider().getAttribute("aria-valuemin")).toBe("17");
  expect(slider().getAttribute("aria-valuemax")).toBe("21");
  point("pointerdown", 50);
  point("pointerup", 130);
  expect(call).toHaveBeenCalledWith("climate", "set_temperature", { temperature: 19 }, { entity_id: ["climate.0", "climate.3", "climate.4"] });
  hass.states["climate.3"].attributes.max_temp = 16;
  list.requestUpdate();
  await list.updateComplete;
  expect(slider()).toBeNull();
});

it("formats fractional Fahrenheit and rechecks the unit and step on release", async () => {
  const { point, call, hass, list, slider, tap } = await mount([
    { id: "climate.room", state: "heat", attributes: { temperature: 68, min_temp: 67, max_temp: 69, target_temp_step: .25 } },
  ], "fr");
  hass.config.unit_system = { temperature: "°F" };
  list.requestUpdate();
  await list.updateComplete;
  tap("temperature:68");
  point("pointerdown", 32);
  point("pointermove", 155);
  await list.updateComplete;
  expect(slider().getAttribute("aria-valuetext")).toBe("68,25°F");
  point("pointerup", 155);
  expect(call).toHaveBeenLastCalledWith("climate", "set_temperature", { temperature: 68.25 }, { entity_id: ["climate.room"] });
  point("pointerdown", 55);
  hass.states["climate.room"].attributes.target_temp_step = 1;
  point("pointerup", 55);
  point("pointerdown", 75);
  hass.config.unit_system.temperature = "°C";
  point("pointerup", 75);
  expect(call).toHaveBeenCalledTimes(2);
});

it("maps the actual panel opening to the blind and ignores stationary taps", async () => {
  const { point, call, slider, list } = await mount(["blind", "shade", "garage"].map((device_class, i) => ({
    id: "cover." + device_class, state: "open", attributes: { device_class, supported_features: 12, current_position: i * 30 },
  })));
  expect(slider().getAttribute("aria-valuenow")).toBeNull();
  point("pointerdown", 40, 100);
  point("pointerup", 40, 102);
  point("pointerdown", 40, 200);
  point("pointermove", 40, 124);
  await list.updateComplete;
  expect(slider().getAttribute("aria-valuenow")).toBe("63");
  expect(call).not.toHaveBeenCalled();
  point("pointerup", 40, 108);
  expect(call.mock.calls).toEqual([["cover", "set_cover_position", { position: 71 }, { entity_id: ["cover.blind", "cover.shade"] }]]);
});

it("sends precise brightness only once and cancels interrupted gestures", async () => {
  const { point, list, hass, call } = await mount(lights);
  const drag = () => {
    point("pointerdown", 40);
    point("pointermove", 90);
  };
  drag();
  point("pointercancel", 90);
  point("pointerup", 104);
  drag();
  point("lostpointercapture", 90);
  point("pointerup", 104);
  point("pointerdown", 40);
  point("pointermove", 41, 150);
  point("pointerup", 104);
  drag();
  list.shadowRoot!.querySelector(".list")!.dispatchEvent(new Event("scroll"));
  point("pointerup", 104);
  drag();
  hass.states["light.dim"].state = "unavailable";
  point("pointerup", 104);
  hass.states["light.dim"].state = "on";
  drag();
  list.offline = true;
  await list.updateComplete;
  list.offline = false;
  point("pointerup", 104);
  drag();
  list.setConfig({ entity: "light.rgb", entities: ["light.rgb"] });
  await list.updateComplete;
  point("pointerup", 104);
  drag();
  expect(call).not.toHaveBeenCalled();
  point("pointerup", 104);
  expect(call.mock.calls).toEqual([["light", "turn_on", { brightness_pct: 37 }, { entity_id: ["light.rgb"] }]]);
});

it("drops interrupted, retargeted, offline and obsolete taps", async () => {
  const { list, hass, button, touch, tap, call } = await mount(lights);
  const dim = button("brightness:50")!;
  touch(dim, "pointerdown");
  touch(dim, "pointercancel");
  touch(dim, "pointerup");
  touch(dim, "pointerdown");
  hass.states["light.dim"].state = "unavailable";
  touch(dim, "pointerup");
  list.offline = true;
  tap("all-on");
  list.offline = false;
  hass.connected = false;
  tap("all-on");
  hass.connected = true;
  touch(dim, "pointerdown");
  list.setConfig({ entity: "light.rgb", entities: ["light.rgb"] });
  await list.updateComplete;
  touch(dim, "pointerup");
  expect(call).not.toHaveBeenCalled();
});

it("ignores an earlier service rejection after a newer preset", async () => {
  const { call, list, tap } = await mount(lights);
  let reject!: () => void;
  call.mockImplementationOnce(() => new Promise<void>((_, fail) => { reject = fail; }));
  tap("brightness:25");
  tap("brightness:75");
  reject();
  await Promise.resolve();
  await list.updateComplete;
  expect(list.shadowRoot!.querySelector(".warn")).toBeNull();
  call.mockRejectedValueOnce(new Error());
  tap("colour:0");
  await Promise.resolve();
  await list.updateComplete;
  expect(list.shadowRoot!.querySelector(".s.warn")).toBeTruthy();
});

const blinds = [25, 70].map((current_position, i) => ({
  id: "cover." + i, state: "open", attributes: { device_class: "blind", supported_features: 12, current_position },
}));

it("requires a grip start and rejects horizontal drift, diagonal and turning blind swipes until release", async () => {
  const { point, call, slider, touch } = await mount(blinds);
  touch(slider(), "pointerdown");
  point("pointerup", 0, 100);
  for (const [dx, dy] of [[43, -13], [-43, 13], [14, 14], [12, -17], [-19, -18], [11, 0]]) {
    point("pointerdown", 100, 150);
    point("pointermove", 100 + dx, 150 + dy);
    point("pointerup", 100 + dx, 150 + dy);
    point("pointerdown", 100, 150);
    point("pointermove", 100 + dx, 150 + dy);
    point("pointerup", 100, 70);
  }
  point("pointerdown", 100, 150);
  point("pointermove", 100, 125);
  point("pointerup", 143, 137);
  expect(call).not.toHaveBeenCalled();
  point("pointerdown", 100, 150);
  point("pointermove", 106, 125);
  point("pointerup", 110, 100);
  expect(call.mock.calls).toEqual([["cover", "set_cover_position", { position: 75 }, { entity_id: ["cover.0", "cover.1"] }]]);
});

it.each([
  { name: "brightness", group: lights, vertical: false },
  { name: "position", group: blinds, vertical: true },
  { name: "temperature", group: [{ id: "climate.room", state: "heat", attributes: { temperature: 20 } }], vertical: false },
])("cancels $name for diagonal starts, multitouch and latest-only target changes", async ({ group, vertical }) => {
  const { point, call, list, hass } = await mount(group);
  let latest = hass;
  list.setConfig({ entity: group[0].id, entities: group.map(e => e.id), latest: () => latest });
  await list.updateComplete;
  const end = (type: string) => point(type, vertical ? 100 : 180, vertical ? 180 : 100);
  for (const [dx, dy] of [[14, 15], [16, 13], [-20, -22]]) {
    point("pointerdown", 100);
    point("pointermove", 100 + dx, 100 + dy);
    end("pointerup");
  }
  point("pointerdown", 100);
  end("pointermove");
  document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, isPrimary: false, pointerId: 2 }));
  end("pointerup");
  point("pointerdown", 100);
  end("pointermove");
  const id = group[0].id;
  latest = { ...hass, states: { ...hass.states, [id]: { ...hass.states[id], state: "unavailable" } } };
  end("pointerup");
  expect(call).not.toHaveBeenCalled();
});

it("shows real mixed positions and keeps the requested position until confirmed or rejected", async () => {
  const { list, slider, point, hass, call, tap } = await mount(blinds);
  const read = () => list.shadowRoot!.querySelector(".read b")!.textContent;
  expect(read()).toBe("Mixed");
  expect(slider().style.getPropertyValue("--low")).toBe("25%");
  expect(slider().style.getPropertyValue("--high")).toBe("70%");
  point("pointerdown", 100, 150);
  point("pointerup", 100, 100);
  await list.updateComplete;
  expect(read()).toBe("75%…");
  for (const b of blinds) hass.states[b.id].attributes.current_position = 75;
  list.requestUpdate();
  await list.updateComplete;
  expect(read()).toBe("75%");
  call.mockRejectedValueOnce(new Error());
  tap("position:50");
  await Promise.resolve();
  await list.updateComplete;
  expect(read()).toBe("75%");
  expect(list.shadowRoot!.querySelector(".warn")).toBeTruthy();
});

it("offers the only shared setpoint even outside the preset list", async () => {
  const { slider, tap, call, list } = await mount([0, 1].map(i => ({
    id: "climate." + i, state: "heat", attributes: { temperature: 19, min_temp: i ? 19 : 15, max_temp: i ? 25 : 19 },
  })));
  expect(slider()).toBeNull();
  expect(list.shadowRoot!.querySelectorAll(".bulk button")).toHaveLength(1);
  tap("temperature:19");
  expect(call).toHaveBeenCalledWith("climate", "set_temperature", { temperature: 19 }, { entity_id: ["climate.0", "climate.1"] });
});

it("retains differing suffixes and expands ambiguous light names before a toggle", async () => {
  const { list, button } = await mount(["North 1", "North 2", "East window", "West window", "Desk", "Desk"].map((name, i) => ({
    id: "light." + i, attributes: { friendly_name: "Winter garden upstairs " + name },
  })));
  expect(button("row:light.0")!.querySelector("strong")!.textContent).toBe("North 1");
  expect(button("row:light.1")!.querySelector("strong")!.textContent).toBe("North 2");
  expect(button("row:light.2")!.querySelector(".full")!.textContent).toContain("East window");
  expect(button("row:light.4")!.querySelector(".full")!.textContent).toContain("light.4");
  expect(list.shadowRoot!.querySelector(".mz.none")).toBeNull();
});
