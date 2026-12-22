import { afterEach, expect, it, vi } from "vitest";
import { WallViewHome, type HomeConfig } from "../src/cards/home";
import { fakeHass } from "./fake-hass";

customElements.define("test-doorbell-home", WallViewHome);
afterEach(() => document.body.replaceChildren());

const scenes = ["scene.one", "scene.two", "scene.three", "scene.four"];
const mode = "input_select.mode";

async function mount(config: Partial<HomeConfig>, language = "en") {
  const hass = fakeHass({ language, areas: [], entities: [
    { id: "vacuum.bot", state: "cleaning", attributes: { supported_features: 20 } },
    { id: "binary_sensor.washer_running", state: "on" },
    { id: mode, state: "A", attributes: { options: ["A", "B", "C", "D"] } },
    ...scenes.map(id => ({ id })),
  ] });
  const card = new WallViewHome();
  card.managed = true;
  card.setConfig({ type: "custom:wallview-home", shortcuts: ["light", "cover", "climate"], ...config });
  card.hass = hass;
  const host = document.createElement("div");
  const open = vi.fn();
  const index = vi.fn();
  host.addEventListener("wallview-doorbell", open);
  host.addEventListener("wallview-index", index);
  document.body.append(host);
  host.attachShadow({ mode: "open" }).append(card);
  card.setActive(true);
  await card.updateComplete;
  const root = card.shadowRoot!;
  const button = (selector: string) => root.querySelector<HTMLButtonElement>(selector)!;
  const bell = button('[data-press="doorbell"]');
  const touch = (type: string, clientX = 0) => bell.dispatchEvent(new PointerEvent(type, {
    bubbles: true, composed: true, isPrimary: true, pointerId: 1, clientX,
  }));
  return { card, hass, root, button, bell, open, index, touch };
}

it.each([["en", "Doorbell"], ["cs-CZ", "Zvonek"], ["fr", "Sonnette"]])("labels the fourth shortcut in %s and moves Rooms to the clock", async (language, label) => {
  const { root, bell, button, open, index } = await mount({ doorbell: true }, language);
  expect(root.querySelectorAll(".shortcuts button")).toHaveLength(4);
  expect(bell.getAttribute("aria-label")).toBe(label);
  expect(bell.textContent).toContain(label);
  bell.click();
  expect(open).toHaveBeenCalledOnce();
  button(".clock button").click();
  expect(index).toHaveBeenCalledOnce();
});

it.each([{ scenes }, { mode }])("preserves four choices and concurrent activities with %o", async config => {
  const { root, button, bell, open, card, index } = await mount({ doorbell: true, ...config });
  expect(root.querySelectorAll(".scenes .scene")).toHaveLength(4);
  expect(root.querySelectorAll(".job")).toHaveLength(2);
  button(".job").click();
  await card.updateComplete;
  expect(button('[aria-label="Pause"]')).toBeTruthy();
  expect(bell.closest(".clock")).toBeTruthy();
  bell.click();
  expect(open).toHaveBeenCalledOnce();
  button('[aria-label="Rooms"]').click();
  expect(index).toHaveBeenCalledOnce();
});

it("keeps Rooms in a smaller grid and omits the doorbell unless configured", async () => {
  const absent = await mount({});
  expect(absent.bell).toBeNull();
  expect(absent.root.querySelector(".actions")).toBeNull();
  expect(absent.root.querySelectorAll(".shortcuts button")).toHaveLength(4);
  const sparse = await mount({ doorbell: true, shortcuts: ["light"] });
  expect(sparse.button('.shortcuts [aria-label="Rooms"]')).toBeTruthy();
  expect(sparse.bell.closest(".shortcuts")).toBeTruthy();
});

it("ignores canceled gestures and fires only once for a tap followed by a pointer click", async () => {
  const { bell, touch, open } = await mount({ doorbell: true });
  const click = () => bell.dispatchEvent(new MouseEvent("click", { detail: 1 }));
  touch("pointerdown");
  touch("pointermove", 32);
  touch("pointerup", 32);
  click();
  touch("pointerdown");
  touch("pointercancel");
  touch("pointerup");
  click();
  expect(open).not.toHaveBeenCalled();
  touch("pointerdown");
  touch("pointerup");
  click();
  expect(open).toHaveBeenCalledOnce();
});

it("checks the latest connection and offline flag even during a press", async () => {
  const { card, hass, bell, touch, open } = await mount({ doorbell: true });
  touch("pointerdown");
  card.latest = { ...hass, connected: false };
  touch("pointerup");
  bell.click();
  card.latest = hass;
  card.offline = true;
  bell.click();
  await card.updateComplete;
  expect(bell.disabled).toBe(true);
  expect(open).not.toHaveBeenCalled();
});
