import { afterEach, expect, it, vi } from "vitest";
import "../src/index";
import type { TileConfig, WallViewTile } from "../src/cards/tile";
import { generateDashboard } from "../src/strategy";
import { fakeHass } from "./fake-hass";

const scene = "scene.night";
const script = "script.leave";
const regular = "scene.day";
const home = () => fakeHass({
  areas: [["room", "Room"]],
  entities: [scene, script, regular, "light.one", "light.two", "light.three", "switch.fan"].map(id => ({ id, area: "room" })),
});

function dashboard() {
  return generateDashboard({
    home: { scenes: [scene, regular] },
    hold_scenes: [scene, script, "light.one"],
    tiles_per_page: 4,
  }, home());
}

it("serializes the hold on Home and every matching room tile, including a script outside Home", () => {
  const { views } = JSON.parse(JSON.stringify(dashboard())) as ReturnType<typeof dashboard>;
  expect(views[0].cards[0].hold_scenes).toEqual([scene, script, "light.one"]);
  expect(views).toHaveLength(3);
  const cards = views.slice(1).flatMap(view => view.cards);
  expect(cards.filter(card => card.hold).map(card => card.entity)).toEqual([scene, script]);
  expect(cards.find(card => card.entity === regular)).not.toHaveProperty("hold");
  const hass = fakeHass({ areas: [["room", "Room"]], entities: [{ id: script, area: "room" }] });
  expect(generateDashboard({ hold_scenes: [script] }, hass).views[1].cards[0]).toMatchObject({ entity: script, hold: true });
});

afterEach(() => {
  document.body.replaceChildren();
  vi.useRealTimers();
});

async function mount(id = scene, compact = false) {
  vi.useFakeTimers();
  const hass = home();
  const call = vi.fn(async (..._args: unknown[]) => {});
  hass.callService = call;
  const tile = document.createElement("wallview-tile") as WallViewTile;
  const bind = (entity: string) => tile.setConfig(dashboard().views.flatMap(view => view.cards).find(card => card.entity === entity) as TileConfig);
  bind(id);
  tile.compact = compact;
  tile.hass = hass;
  document.body.append(tile);
  await tile.updateComplete;
  const body = tile.shadowRoot!.querySelector<HTMLElement>(".tile")!;
  const point = (type: string, clientX = 0) => body.dispatchEvent(new PointerEvent(type, {
    bubbles: true, composed: true, pointerId: 1, isPrimary: true, clientX,
  }));
  return { tile, hass, call, bind, point, body };
}

it.each([scene, script])("requires one full second for %s and sends once on a continuous press", async id => {
  const { point, call, body } = await mount(id, id === script);
  expect(body.textContent).toContain("Hold");
  point("pointerdown");
  vi.advanceTimersByTime(999);
  point("pointerup");
  expect(call).not.toHaveBeenCalled();
  point("pointerdown");
  vi.advanceTimersByTime(1000);
  expect(call).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(2000);
  point("pointerup");
  expect(call.mock.calls).toEqual([[id.split(".")[0], "turn_on", {}, { entity_id: id }]]);
});

it("keeps a plain scene on tap", async () => {
  const { point, call } = await mount(regular);
  point("pointerdown");
  point("pointerup");
  expect(call.mock.calls).toEqual([["scene", "turn_on", {}, { entity_id: regular }]]);
});

it.each(["pointercancel", "pointerleave", "lostpointercapture", "pointermove", "remove", "state", "unavailable", "missing", "disconnect", "offline", "deactivate", "rebind", "unhold"])("cancels the original hold on %s", async reason => {
  const { tile, hass, point, call, bind } = await mount();
  point("pointerdown");
  vi.advanceTimersByTime(500);
  switch (reason) {
    case "remove": tile.remove(); document.body.append(tile); break;
    case "state":
    case "unavailable": tile.hass = { ...hass, states: { ...hass.states, [scene]: { ...hass.states[scene], state: reason } } }; break;
    case "missing": tile.hass = { ...hass, states: {} }; break;
    case "disconnect": tile.hass = { ...hass, connected: false }; break;
    case "offline": tile.offline = true; tile.offline = false; break;
    case "deactivate": tile.setActive(false); tile.setActive(true); break;
    case "rebind": bind(script); bind(scene); break;
    case "unhold": tile.setConfig({ ...tile.config, hold: false }); break;
    default: point(reason, 12);
  }
  tile.hass = hass;
  await tile.updateComplete;
  vi.advanceTimersByTime(1000);
  point("pointerup");
  expect(call).not.toHaveBeenCalled();
});

it("does not turn a held gesture into a tap on a reused tile", async () => {
  const { tile, bind, point, call } = await mount();
  point("pointerdown");
  bind(regular);
  await tile.updateComplete;
  point("pointerup");
  expect(call).not.toHaveBeenCalled();
});

it("refuses a second gesture begun while the first call was pending", async () => {
  const { point, call } = await mount();
  point("pointerdown");
  vi.advanceTimersByTime(1000);
  point("pointerup");
  point("pointerdown");
  await vi.advanceTimersByTimeAsync(1000);
  point("pointerup");
  expect(call).toHaveBeenCalledTimes(1);
});

it("ignores a late reply after rebinding while another run is pending", async () => {
  const { tile, point, call, bind } = await mount();
  let resolve!: () => void;
  call.mockImplementationOnce(() => new Promise<void>(done => { resolve = done; }));
  call.mockImplementationOnce(() => new Promise<void>(() => {}));
  const hold = () => {
    point("pointerdown");
    vi.advanceTimersByTime(1000);
    point("pointerup");
  };
  hold();
  bind(script);
  await tile.updateComplete;
  hold();
  resolve();
  await vi.advanceTimersByTimeAsync(0);
  expect(tile.shadowRoot!.querySelector(".pending")).toBeTruthy();
  hold();
  expect(call.mock.calls.map(args => args[3])).toEqual([{ entity_id: scene }, { entity_id: script }]);
});

it("retains the 600 ms details gesture on a light", async () => {
  const { tile, point, call, hass } = await mount("light.one");
  hass.states["light.one"].attributes.supported_color_modes = ["brightness"];
  tile.hass = hass;
  await tile.updateComplete;
  const details = vi.fn();
  tile.addEventListener("wallview-details", details);
  point("pointerdown");
  vi.advanceTimersByTime(600);
  expect(details).toHaveBeenCalledTimes(1);
  point("pointerup");
  expect(call).not.toHaveBeenCalled();
});
