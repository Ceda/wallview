import { afterEach, expect, it, vi } from "vitest";
import "../src/index";
import { WallViewPanel } from "../src/panel";
import "../src/details/index";
import type { WallViewCoverDetail } from "../src/details/cover";
import { fakeHass } from "./fake-hass";

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
});

async function mount() {
  vi.useFakeTimers();
  const id = "cover.blind";
  const attributes = { device_class: "blind", supported_features: 15, current_position: 50 };
  const hass = fakeHass({ areas: [], entities: [{ id, state: "open", attributes }] });
  const call = vi.fn(async (..._args: unknown[]) => {});
  hass.callService = call;
  const detail = document.createElement("wallview-cover-impl") as WallViewCoverDetail;
  detail.hass = hass;
  detail.setConfig({ entity: id });
  document.body.append(detail);
  await detail.updateComplete;
  const win = detail.shadowRoot!.querySelector<HTMLElement>(".win")!;
  const value = detail.shadowRoot!.querySelector(".big")!;
  const point = (type: string, dx = 0, dy = 0, pointerId = 1, isPrimary = true) =>
    win.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, pointerId, isPrimary, clientX: 80 + dx, clientY: 180 + dy }));
  point("pointerdown");
  return { call, detail, hass, point, value };
}

it("ignores 13px of vertical drift over a 43px horizontal swipe", async () => {
  const { call, point } = await mount();
  point("pointermove", 43, -13);
  point("pointerup", 43, -13);
  expect(call).not.toHaveBeenCalled();
});

it.each([[-20, 20], [20, -22], [15, 2]])("rejects initial movement (%i, %i) even if it later turns vertical", async (x, y) => {
  const { call, point, value } = await mount();
  const initial = value.textContent;
  point("pointermove", x, y);
  const preview = value.textContent;
  point("pointermove", 0, -60);
  point("pointerup", 0, -60);
  expect(call).not.toHaveBeenCalled();
  expect(preview).toBe(initial);
  expect(value.textContent).toBe(initial);
});

it.each(["pointercancel", "lostpointercapture"])("discards the preview on %s", async type => {
  const { call, point, value } = await mount();
  const initial = value.textContent;
  point("pointermove", 2, -60);
  expect(value.textContent).not.toBe(initial);
  point(type);
  point("pointerup", 2, -60);
  expect(call).not.toHaveBeenCalled();
  expect(value.textContent).toBe(initial);
});

it("starts a replacement drag from the confirmed position", async () => {
  const { call, point } = await mount();
  point("pointermove", 0, -60);
  point("pointerdown", 0, 0, 2);
  point("pointerup", 0, -60);
  point("pointermove", 0, 60, 2);
  point("pointerup", 0, 60, 2);
  expect(call.mock.calls).toEqual([["cover", "set_cover_position", { position: 25 }, { entity_id: "cover.blind" }]]);
});

it("cancels when a second finger touches the window", async () => {
  const { call, point } = await mount();
  point("pointermove", 0, -60);
  point("pointerdown", 0, 0, 2, false);
  point("pointerup", 0, -60);
  expect(call).not.toHaveBeenCalled();
});

it.each(["detach", "offline", "garage", "unsupported"])("drops a drag on %s", async reason => {
  const { call, detail, hass, point } = await mount();
  point("pointermove", 0, -60);
  const attrs = hass.states["cover.blind"].attributes;
  if (reason === "detach") detail.remove();
  if (reason === "offline") {
    detail.hass = { ...hass, connected: false };
    await detail.updateComplete;
    detail.hass = { ...hass, connected: true };
    await detail.updateComplete;
  }
  if (reason === "garage") attrs.device_class = "garage";
  if (reason === "unsupported") attrs.supported_features = 8;
  point("pointerup", 0, -60);
  expect(call).not.toHaveBeenCalled();
});

it("locks a vertical drag after small jitter and sends once", async () => {
  const { call, point } = await mount();
  point("pointermove", 8, 2);
  point("pointermove", 3, -20);
  point("pointermove", 70, -60);
  point("pointerup", 70, -60);
  point("lostpointercapture");
  expect(call.mock.calls).toEqual([["cover", "set_cover_position", { position: 75 }, { entity_id: "cover.blind" }]]);
});

it.each(["on the readout", "outside the panel"])("cancels a nested blind drag on a second touch %s", async location => {
  vi.useFakeTimers();
  const id = "cover.unit_0";
  const attributes = { device_class: "blind", supported_features: 15, current_position: 25 };
  const hass = fakeHass({ areas: [], entities: [{ id, state: "open", attributes }] });
  const call = vi.fn(async (..._args: unknown[]) => {});
  hass.callService = call;
  const panel = new WallViewPanel();
  panel.panel = { component_name: "custom", url_path: "wallview", config: { version: "test" } };
  panel.hass = hass;
  document.body.append(panel);
  await vi.advanceTimersByTimeAsync(100);
  panel.dispatchEvent(new CustomEvent("wallview-details", { cancelable: true, detail: { config: { entity: id } } }));
  await vi.advanceTimersByTimeAsync(100);
  const root = panel.shadowRoot!.querySelector(".ov.open > wallview-cover-impl")!.shadowRoot!;
  const win = root.querySelector(".win")!;
  const value = root.querySelector(".big")!;
  const other = location === "on the readout" ? value : document.body;
  const touch = (target: Element, type: string, pointerId: number, x: number, y: number) =>
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, pointerType: "touch", pointerId, isPrimary: pointerId === 1, clientX: x, clientY: y }));
  const drag = () => {
    touch(win, "pointerdown", 1, 81, 181);
    touch(win, "pointermove", 1, 82, 133);
  };
  const initial = value.textContent;
  drag();
  expect(value.textContent).not.toBe(initial);
  touch(other, "pointerdown", 2, 200, 80);
  expect(value.textContent).toBe(initial);
  touch(win, "pointerup", 1, 82, 133);
  touch(other, "pointerup", 2, 200, 80);
  expect(call).not.toHaveBeenCalled();
  drag();
  touch(win, "pointerup", 1, 82, 133);
  expect(call.mock.calls).toEqual([["cover", "set_cover_position", { position: 45 }, { entity_id: id }]]);
});
