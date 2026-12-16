import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../src/index";
import "../src/panel";
import type { WallViewHome } from "../src/cards/home";
import type { WallViewTile } from "../src/cards/tile";
import type { WallViewPanel } from "../src/panel";
import { generateDashboard } from "../src/strategy";
import { fakeHass } from "./fake-hass";

const one = "scene.one";
const two = "scene.two";
const script = "script.run";
const strategy = { type: "custom:wallview", hidden_areas: ["private"], home: { scenes: [one, two] }, hold_scenes: [one, script] };

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
});

function point(node: Element, type: string, pointerId = 1) {
  node.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, isPrimary: pointerId === 1, pointerId }));
}

async function mount(room: boolean, mode = "generated", entity = one) {
  const hass = fakeHass({
    areas: [["room", "Room"], ["private", "Private"]],
    devices: [{ id: "device", area: "room" }],
    entities: [{ id: one, device: "device" }, { id: two }, { id: script, area: "room" }, { id: "sensor.other" }],
  });
  const call = vi.fn(async (..._args: unknown[]) => {});
  hass.callService = call;
  const saved = JSON.parse(JSON.stringify(generateDashboard(strategy, hass)));
  if (mode !== "saved") for (const card of saved.views[1].cards) delete card.hold;
  if (mode === "legacy") delete saved.wallview;
  if (mode === "dashboard") delete saved.views[0].cards[0].hold_scenes;
  if (mode === "explicit") {
    saved.wallview.hold_scenes = [script];
    saved.views[0].cards[0].hold_scenes = [one];
    saved.views[1].cards.find((card: { entity: string }) => card.entity === one).hold = true;
  }
  if (mode === "conditional") {
    for (const view of saved.views) for (const card of view.cards) {
      card.visibility = [{ condition: "state", entity: "sensor.other", state: "off" }];
    }
  }
  let reload!: () => void;
  hass.connection.subscribeEvents = async callback => {
    reload = () => callback({ data: { url_path: "own" } });
    return () => {};
  };
  hass.connection.sendMessagePromise = async () => mode === "generated" ? { strategy } as never : saved;
  const panel = document.createElement("wallview-panel-impl") as WallViewPanel;
  panel.panel = { component_name: "custom", url_path: "wallview", config: { version: "test", dashboard: "own" } };
  panel.hass = hass;
  document.body.append(panel);
  await vi.advanceTimersByTimeAsync(100);
  if (room) panel.jump(1);
  const home = panel.shadowRoot!.querySelector<WallViewHome>("wallview-home")!;
  const tile = [...panel.shadowRoot!.querySelectorAll<WallViewTile>("wallview-tile")].find(card => card.config.entity === entity)!;
  const node = (room ? tile : home).shadowRoot!.querySelector<HTMLElement>(`[data-scene="${entity}"]`)!;
  return { panel, home, node, hass, call, reload };
}

it.each([100, 1001])("never dispatches the held or replacement scene on release at %i ms", async delay => {
  const { home, node, call } = await mount(false);
  point(node, "pointerdown");
  home.setConfig({ ...home.config, scenes: [two], hold_scenes: [] });
  await home.updateComplete;
  expect(node.dataset.press).toBe("scene:" + two);
  vi.advanceTimersByTime(delay);
  point(node, "pointerup");
  expect(call).not.toHaveBeenCalled();
});

it.each(["remove", "deactivate", "offline", "state", "unhold"])("cancels a transient Home change on %s", async reason => {
  const { panel, home, hass, node, call } = await mount(false);
  point(node, "pointerdown");
  const config = home.config;
  if (reason === "remove") home.parentElement!.append(home);
  if (reason === "deactivate") { home.setActive(false); home.setActive(true); }
  if (reason === "offline") { home.offline = true; home.offline = false; }
  if (reason === "state") {
    panel.hass = { ...hass, states: { ...hass.states, [one]: { ...hass.states[one], state: "changed" } } };
    panel.hass = hass;
  }
  if (reason === "unhold") { home.setConfig({ ...config, hold_scenes: [] }); home.setConfig(config); }
  await home.updateComplete;
  expect(node.hasAttribute("data-holding")).toBe(false);
  vi.advanceTimersByTime(1001);
  point(node, "pointerup");
  expect(call).not.toHaveBeenCalled();
});

for (const room of [false, true]) {
  const target = room ? "room tile" : "Home";
  for (const mode of ["generated", "saved"]) {
    it.each(["device", "area", "source", "disconnect", "reload", "contact", "release", "hidden", "page"])(
      `cancels a ${mode} ${target} hold on %s even after restoration`, async reason => {
        const { panel, hass, node, call, reload } = await mount(room, mode);
        point(node, "pointerdown");
        expect(node.hasAttribute("data-holding")).toBe(true);
        switch (reason) {
          case "device": panel.hass = { ...hass, devices: { device: { ...hass.devices.device, area_id: "private" } } }; break;
          case "area": panel.hass = { ...hass, areas: {} }; break;
          case "source": panel.hass = { ...hass, connection: { ...hass.connection } }; break;
          case "disconnect": panel.hass = { ...hass, connected: false }; break;
          case "reload": reload(); break;
          case "contact": point(document.body, "pointerdown", 2); break;
          case "release": point(document.body, "pointerup"); break;
          case "hidden": panel.hass = { ...hass, entities: { ...hass.entities, [one]: { ...hass.entities[one], hidden: true } } }; break;
          case "page": panel.jump(+!room); panel.jump(+room); break;
        }
        panel.hass = hass;
        expect(node.hasAttribute("data-holding")).toBe(false);
        await vi.advanceTimersByTimeAsync(1001);
        point(node, "pointerup");
        expect(call).not.toHaveBeenCalled();
      });

    it(`keeps a ${mode} ${target} hold across unrelated changes and uses the latest service`, async () => {
      const { panel, hass, node, call } = await mount(room, mode);
      const latest = vi.fn(async (..._args: unknown[]) => {});
      point(node, "pointerdown");
      panel.hass = { ...hass, callService: latest, states: { ...hass.states, "sensor.other": { ...hass.states["sensor.other"], state: "2" } } };
      vi.advanceTimersByTime(1000);
      point(node, "pointerup");
      expect(call).not.toHaveBeenCalled();
      expect(latest.mock.calls).toEqual([["scene", "turn_on", {}, { entity_id: one }]]);
    });
  }

  it(`cancels a ${target} hold if its slot disappears and returns`, async () => {
    const { panel, hass, node, call } = await mount(room, "conditional");
    point(node, "pointerdown");
    expect(node.hasAttribute("data-holding")).toBe(true);
    panel.hass = { ...hass, states: { ...hass.states, "sensor.other": { ...hass.states["sensor.other"], state: "on" } } };
    panel.hass = hass;
    vi.advanceTimersByTime(1000);
    point(node, "pointerup");
    expect(call).not.toHaveBeenCalled();
  });

  it.each(["saved", "legacy", "dashboard", "explicit"])(`enforces %s holds on ${target}`, async mode => {
    const { call, node } = await mount(room, mode);
    point(node, "pointerdown");
    point(node, "pointerup");
    expect(call).not.toHaveBeenCalled();
    point(node, "pointerdown");
    vi.advanceTimersByTime(1000);
    point(node, "pointerup");
    expect(call).toHaveBeenCalledTimes(1);
  });
}

it("restores a held script outside Home from dashboard policy", async () => {
  const { node, call } = await mount(true, "dashboard", script);
  point(node, "pointerdown");
  point(node, "pointerup");
  expect(call).not.toHaveBeenCalled();
  point(node, "pointerdown");
  vi.advanceTimersByTime(1000);
  expect(call.mock.calls).toEqual([["script", "turn_on", {}, { entity_id: script }]]);
});
