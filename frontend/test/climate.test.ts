import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../src/index";
import "../src/details/index";
import type { HomeAssistant } from "../src/hass";
import { fakeHass } from "./fake-hass";

type Climate = HTMLElement & { hass: HomeAssistant; overlay: boolean; setConfig(config: unknown): void; onPress(action: string): void; updateComplete: Promise<boolean> };
type Call = { domain: string; service: string; data: unknown };

const base = { min_temp: 7, max_temp: 35, target_temp_step: 0.5, hvac_modes: ["off", "heat"] };

const make = (attributes: Record<string, unknown>, state = "heat"): { hass: HomeAssistant; calls: Call[] } => {
  const hass = fakeHass({ areas: [], entities: [{ id: "climate.room", state, attributes: { ...base, ...attributes } }] });
  const calls: Call[] = [];
  hass.callService = (async (domain: string, service: string, data: unknown) => {
    calls.push({ domain, service, data });
  }) as HomeAssistant["callService"];
  return { hass, calls };
};

const mount = async (hass: HomeAssistant): Promise<Climate> => {
  const element = document.createElement("wallview-climate-impl") as Climate;
  element.overlay = true;
  element.setConfig({ type: "custom:wallview-tile", entity: "climate.room" });
  element.hass = hass;
  document.body.append(element);
  await element.updateComplete;
  return element;
};

const withAttributes = (hass: HomeAssistant, attributes: Record<string, unknown>): HomeAssistant => ({
  ...hass,
  states: { ...hass.states, "climate.room": { ...hass.states["climate.room"], attributes: { ...hass.states["climate.room"].attributes, ...attributes } } },
});

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

describe("a thermostat without a target temperature", () => {
  it.each([
    ["null", { temperature: null, current_temperature: 20 }],
    ["omitted", { current_temperature: 20 }],
    ["a range only", { temperature: null, target_temp_low: 19, target_temp_high: 24, current_temperature: 20 }],
    ["not a number", { temperature: "", current_temperature: 20 }],
  ])("offers no stepping and sends nothing with %s", async (_name, attributes) => {
    const { hass, calls } = make(attributes);
    const climate = await mount(hass);
    expect(climate.shadowRoot!.querySelector(".plus")).toBe(null);
    expect(climate.shadowRoot!.querySelector(".minus")).toBe(null);
    climate.onPress("plus");
    climate.onPress("minus");
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("shows the current temperature, or a dash when that is missing too", async () => {
    const { hass } = make({ temperature: null, current_temperature: 20 });
    const climate = await mount(hass);
    expect(climate.shadowRoot!.querySelector(".num")!.textContent).toBe("20.0°");
    climate.hass = withAttributes(hass, { current_temperature: null });
    await climate.updateComplete;
    expect(climate.shadowRoot!.querySelector(".num")!.textContent).toBe("—");
  });

  it("does not send a step when the target disappears before the debounce ends", async () => {
    const { hass, calls } = make({ temperature: 21, current_temperature: 20 });
    const climate = await mount(hass);
    climate.onPress("plus");
    climate.hass = withAttributes(hass, { temperature: null });
    await climate.updateComplete;
    vi.advanceTimersByTime(2000);
    expect(calls).toEqual([]);
  });

  it("still steps a real target", async () => {
    const { hass, calls } = make({ temperature: 21, current_temperature: 20 });
    const climate = await mount(hass);
    climate.onPress("plus");
    vi.advanceTimersByTime(900);
    expect(calls).toEqual([{ domain: "climate", service: "set_temperature", data: { temperature: 21.5 } }]);
  });

  it("steps a target of zero", async () => {
    const { hass, calls } = make({ temperature: 0, min_temp: -5, current_temperature: 1 });
    const climate = await mount(hass);
    climate.onPress("plus");
    vi.advanceTimersByTime(900);
    expect(calls).toEqual([{ domain: "climate", service: "set_temperature", data: { temperature: 0.5 } }]);
  });
});
