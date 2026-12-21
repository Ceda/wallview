import { afterEach, expect, it, vi } from "vitest";
import { WallViewGroup } from "../src/cards/group";
import { fakeHass, type FakeEntity } from "./fake-hass";

customElements.define("test-manual-group", WallViewGroup);

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
});

async function mount(entities: FakeEntity[], room?: string, compact = false) {
  const hass = fakeHass({ areas: [["room", "Room"]], entities });
  const call = vi.spyOn(hass, "callService");
  const details = vi.fn();
  const group = new WallViewGroup();
  group.compact = compact;
  group.setConfig({ type: "custom:wallview-group", entities: entities.map(e => e.id), room });
  group.hass = hass;
  group.addEventListener("wallview-details", details);
  document.body.append(group);
  await group.updateComplete;
  const element = (action: string) => group.shadowRoot!.querySelector<HTMLElement>(`[data-press="${action}"]`)!;
  const press = (action: string, change?: () => void) => {
    const target = element(action);
    const pointer = (type: string) => target.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, isPrimary: true, pointerId: 1 }));
    pointer("pointerdown");
    change?.();
    pointer("pointerup");
  };
  return { hass, call, details, group, element, press };
}

it.each(["scene", "script", "lock", "button", "alarm_control_panel", "climate", "sensor"])("opens details for %s without sending a command", async domain => {
  const { press, call, details } = await mount([{ id: domain + ".one" }]);
  press("body");
  expect(call).not.toHaveBeenCalled();
  expect(details).toHaveBeenCalledOnce();
});

it.each([["light.one", "scene.two"], ["script.one", "light.two"], ["cover.one", "light.two"], ["light.one", "switch.two"]])("keeps %s and %s together for inspection only", async (a, b) => {
  const { press, call, details, hass } = await mount([{ id: a }, { id: b }], undefined, true);
  delete hass.states[b];
  press("body");
  expect(call).not.toHaveBeenCalled();
  expect(details.mock.calls[0][0].detail.config.entities).toEqual([a, b]);
});

it.each(["light", "switch", "fan", "input_boolean"])("dispatches once to live %s members without requiring a registry", async domain => {
  const id = domain + ".one";
  const { press, call, hass } = await mount([{ id }, { id }, { id: domain + ".unknown", state: "unknown" }, { id: domain + ".away", state: "unavailable" }]);
  delete hass.entities[id];
  press("body");
  expect(call.mock.calls).toEqual([[domain, "turn_on", {}, { entity_id: [id] }]]);
});

const cover = (id: string, supported_features: unknown, device_class = "blind", state = "closed") =>
  ({ id: "cover." + id, state, attributes: { device_class, supported_features } });

it.each(["open", "close", "stop"])("filters %s by capability and excludes protected and aggregate covers", async action => {
  vi.useFakeTimers();
  const { group, press, call, hass } = await mount([
    cover("up", 1), cover("down", 2), cover("halt", 8, "blind", action === "stop" ? "opening" : "closed"),
    cover("garage", 15, "garage", "opening"), cover("gate", 15, "gate"), cover("door", 15, "door"),
    cover("group", 15), cover("nested", 15), cover("unknown", 15, "blind", "unknown"), cover("bad", "15"),
  ]);
  hass.entities["cover.group"].platform = "group";
  hass.states["cover.nested"].attributes.entity_id = ["cover.gate"];
  vi.advanceTimersByTime(601);
  await group.updateComplete;
  press(action);
  const target = action === "open" ? "up" : action === "close" ? "down" : "halt";
  expect(call.mock.calls).toEqual([["cover", action + "_cover", {}, { entity_id: ["cover." + target] }]]);
});

it("leaves a door accessible through details with both direct buttons disabled", async () => {
  const { element, press, call, details } = await mount([cover("door", 15, "door")]);
  for (const action of ["open", "close"]) {
    expect(element(action).hasAttribute("disabled")).toBe(true);
    press(action);
  }
  press("body");
  expect(details).toHaveBeenCalledOnce();
  expect(call).not.toHaveBeenCalled();
});

it.each([cover("left", 2), cover("left", 15, "gate")])("cancels the whole gesture when a cover changes eligibility", async replacement => {
  const right = cover("right", 15);
  const { group, call, press } = await mount([cover("left", 15), right]);
  const latest = fakeHass({ areas: [], entities: [replacement, right] });
  latest.callService = call;
  press("open", () => { group.latest = latest; });
  expect(call).not.toHaveBeenCalled();
  press("open");
  expect(call.mock.calls).toEqual([["cover", "open_cover", {}, { entity_id: ["cover.right"] }]]);
});

it("cancels a room toggle when a member moves and rechecks scope on the next tap", async () => {
  const { hass, press, call } = await mount([{ id: "light.a", area: "room" }, { id: "light.b", area: "room" }], "room");
  press("body", () => { hass.entities["light.a"].area_id = "elsewhere"; });
  expect(call).not.toHaveBeenCalled();
  press("body");
  expect(call.mock.calls).toEqual([["light", "turn_on", {}, { entity_id: ["light.b"] }]]);
});
