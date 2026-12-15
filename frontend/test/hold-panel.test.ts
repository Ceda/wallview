import { afterEach, describe, expect, it } from "vitest";
import "../src/index";
import "../src/panel";
import "../src/details/index";
import type { HomeAssistant } from "../src/hass";
import { fakeHass } from "./fake-hass";

type Panel = HTMLElement & { hass: HomeAssistant; panel: unknown; jump(i: number): void };

const settle = async (ms = 100) => new Promise((resolve) => setTimeout(resolve, ms));

const make = () => {
  const hass = fakeHass({
    areas: [["study", "Study"]],
    entities: [
      { id: "scene.evening", state: "2026-12-02T00:00:00Z" },
      { id: "light.lamp", area: "study", state: "off", attributes: { supported_color_modes: ["color_temp"] } },
    ],
  });
  const calls: string[] = [];
  hass.callService = (async (domain: string, service: string) => {
    calls.push(`${domain}.${service}`);
  }) as HomeAssistant["callService"];
  hass.connection.sendMessagePromise = (async () => ({ strategy: { type: "custom:wallview", hold_scenes: ["scene.evening"] } })) as never;
  return { hass, calls };
};

const mount = async (hass: HomeAssistant): Promise<Panel> => {
  const panel = document.createElement("wallview-panel-impl") as Panel;
  panel.panel = { component_name: "custom", url_path: "wallview", config: { version: "test", dashboard: "own" } };
  panel.hass = hass;
  document.body.append(panel);
  await settle(300);
  return panel;
};

const sceneNode = (panel: Panel): HTMLElement => {
  const home = panel.shadowRoot!.querySelector("wallview-home")!;
  return home.shadowRoot!.querySelector(".scene[data-hold]") as HTMLElement;
};

const press = (node: HTMLElement) => node.dispatchEvent(new PointerEvent("pointerdown", { pointerId: 1, isPrimary: true, bubbles: true, composed: true, clientX: 10, clientY: 10 }));

afterEach(() => {
  document.body.replaceChildren();
});

describe("a hold on Home while the panel changes around it", () => {
  it("runs after the full hold", async () => {
    const { hass, calls } = make();
    const panel = await mount(hass);
    press(sceneNode(panel));
    await settle(1200);
    expect(calls).toEqual(["scene.turn_on"]);
  });

  it("does not run when a detail screen opens over it", async () => {
    const { hass, calls } = make();
    const panel = await mount(hass);
    press(sceneNode(panel));
    await settle(300);
    panel.dispatchEvent(new CustomEvent("wallview-details", { cancelable: true, detail: { config: { type: "custom:wallview-tile", entity: "light.lamp" } } }));
    await settle(1200);
    expect(calls).toEqual([]);
  });

  it("does not run when the pager moves to another page", async () => {
    const { hass, calls } = make();
    const panel = await mount(hass);
    press(sceneNode(panel));
    await settle(300);
    panel.jump(1);
    await settle(1200);
    expect(calls).toEqual([]);
  });
});
