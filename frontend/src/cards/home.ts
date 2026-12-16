import { css, html, nothing } from "lit";
import { dateFormat, formatDate, formatTimeParts, numberFormat } from "../fmt";
import { domainOf, type HassEntity, type HomeAssistant } from "../hass";
import { lights, lightsOn, t } from "../i18n";
import { icon, type IconName } from "../icons";
import { entityName } from "../names";
import type { CardConfig } from "../strategy";
import { disabledOpacity, tokens } from "../tokens";
import { FormatCache } from "../updates";
import { fire, WallViewCard } from "./base";

const formats = new FormatCache();

export interface HomeConfig extends CardConfig {
  lightScope?: string[];
  shortcuts?: ("light" | "cover" | "climate")[];
  weather?: string;
  temperature?: string;
  humidity?: string;
  scenes?: string[];
  hold_scenes?: string[];
  mode?: string;
}

interface LightSnapshot {
  entity_id: string;
  data: Record<string, unknown>;
}

interface Candidates {
  entities: unknown;
  devices: unknown;
  lights: string[];
  open: string[];
}

const AGGREGATE_MS = 500;
const UNDO_MS = 6000;
const UNDO_ARM_MS = 600;
const DONE_MS = 1500;
const HOLD_MS = 1000;
const HINT_MS = 1500;
const OPEN_CLASSES = new Set(["door", "window", "garage_door", "opening"]);
const COLOR_KEYS: Record<string, string> = { color_temp: "color_temp_kelvin", hs: "hs_color", rgb: "rgb_color", rgbw: "rgbw_color", rgbww: "rgbww_color", xy: "xy_color" };
const WEATHER_ICONS: Record<string, IconName> = { sunny: "sun", "clear-night": "moon", cloudy: "cloud", partlycloudy: "cloudsun", rainy: "rain", pouring: "rain", "lightning-rainy": "rain", snowy: "snow", "snowy-rainy": "snow", fog: "cloud" };

const counted = (hass: HomeAssistant, id: string): boolean => {
  const entry = hass.entities[id];
  if (!entry || entry.hidden || entry.entity_category) return false;
  return !(entry.device_id && hass.devices[entry.device_id]?.manufacturer === "WallView");
};

const areaOf = (hass: HomeAssistant, id: string): string | undefined => {
  const entry = hass.entities[id];
  return entry?.area_id ?? (entry?.device_id ? hass.devices[entry.device_id]?.area_id ?? undefined : undefined);
};

export const candidates = (hass: HomeAssistant): Candidates => {
  const lightIds: string[] = [];
  const open: string[] = [];
  for (const id of Object.keys(hass.entities)) {
    const dot = id.indexOf(".");
    const domain = id.slice(0, dot);
    if (domain !== "light" && domain !== "binary_sensor" && domain !== "lock" && domain !== "cover") continue;
    if (!counted(hass, id)) continue;
    const s = hass.states[id];
    if (!s) continue;
    const cls = String(s.attributes.device_class ?? "");
    if (domain === "light" && !Array.isArray(s.attributes.entity_id)) lightIds.push(id);
    else if (domain === "binary_sensor" && OPEN_CLASSES.has(cls)) open.push(id);
    else if (domain === "lock") open.push(id);
    else if (domain === "cover" && (cls === "garage" || cls === "gate")) open.push(id);
  }
  return { entities: hass.entities, devices: hass.devices, lights: lightIds, open };
};

export const isOpen = (s: HassEntity | undefined): boolean => {
  if (!s) return false;
  const domain = domainOf(s.entity_id);
  if (domain === "binary_sensor") return s.state === "on";
  if (domain === "lock") return s.state === "unlocked" || s.state === "open";
  return s.state !== "closed" && s.state !== "unavailable";
};

export const snapshot = (hass: HomeAssistant, ids: string[]): LightSnapshot[] =>
  ids.map((id) => {
    const s = hass.states[id];
    const data: Record<string, unknown> = {};
    if (s.attributes.color_mode === "white") {
      data.white = typeof s.attributes.brightness === "number" ? s.attributes.brightness : true;
      return { entity_id: id, data };
    }
    if (typeof s.attributes.brightness === "number") data.brightness = s.attributes.brightness;
    const key = COLOR_KEYS[String(s.attributes.color_mode ?? "")];
    if (key && s.attributes[key] !== undefined && s.attributes[key] !== null) data[key] = s.attributes[key];
    return { entity_id: id, data };
  });

export const restoreCalls = (lightList: LightSnapshot[]): { data: Record<string, unknown>; entity_id: string[] }[] => {
  const calls = new Map<string, { data: Record<string, unknown>; entity_id: string[] }>();
  for (const light of lightList) {
    const key = JSON.stringify(light.data);
    const call = calls.get(key);
    if (call) call.entity_id.push(light.entity_id);
    else calls.set(key, { data: light.data, entity_id: [light.entity_id] });
  }
  return [...calls.values()];
};

const openIcon = (s: HassEntity): IconName => {
  const domain = domainOf(s.entity_id);
  if (domain === "lock") return "unlock";
  if (domain === "cover") return "garage";
  return s.attributes.device_class === "window" ? "window" : "door";
};

export function atmosphere(hass: HomeAssistant, id?: string, lit = 0) {
  const now = new Date();
  const parts = dateFormat("en", {timeZone:hass.config?.time_zone,month:"numeric",hour:"numeric",minute:"numeric",hourCycle:"h23"}).formatToParts(now);
  const part = (key:string) => Number(parts.find(p => p.type === key)?.value);
  const hour = part("hour") + part("minute") / 60;
  const weather = hass.states[id ?? ""]?.state ?? "";
  const sun = hass.states["sun.sun"];
  const night = sun?.state === "below_horizon" || (sun?.state !== "above_horizon" && (hour < 6 || hour >= 18));
  const direction = Number(sun?.attributes.azimuth);
  const travel = !night && Number.isFinite(direction) ? Math.min(1, Math.max(0, (direction - 60) / 240)) : Math.min(1, ((hour + (night ? 6 : 18)) % 24) / 12);
  const winter = part("month") % 12 < 3 || weather.includes("snow");
  const asset = (path: string) => new URL("dusk/" + path, import.meta.url);
  const house = asset("house.svg");
  house.hash = [winter && "winter", lit && "lit"].filter(Boolean).join("-");
  const effect = /^(rainy|pouring|snowy|snowy-rainy|cloudy|partlycloudy|fog|lightning|lightning-rainy)$/.test(weather) ? weather : night ? "night" : "";
  const weatherUrl = effect ? asset("weather.svg#" + effect).href : "";
  return { night, travel, house, effect, weatherUrl };
}

export class WallViewHome extends WallViewCard<HomeConfig> {
  static styles = [
    tokens,
    css`
      :host{display:block;position:relative;height:288px}
      .sky{position:absolute;inset:0 0 auto;height:148px;overflow:hidden;background:linear-gradient(var(--wv-surface),var(--wv-primary-light))}
      .sky img{position:absolute;inset:0;width:100%;height:100%}
      .sky i{position:absolute;width:24px;height:24px;border-radius:50%;background:var(--wv-warning-pale);transition:transform 60s linear}
      .sky.night{background:linear-gradient(var(--wv-surface),var(--wv-primary-fill))}
      .night i{background:var(--wv-text)}
      .clock{position:absolute;left:12px;right:0;top:22px;font-size:52px;font-weight:500;letter-spacing:-2px;line-height:58px;white-space:nowrap}
      .clock:has(small){font-size:41px}
      .date,.vals{white-space:nowrap;text-overflow:ellipsis;overflow:hidden}
      .scenes.shortcuts{grid-template-columns:repeat(2,minmax(0,1fr));grid-auto-rows:1fr}
      .shortcuts button:last-child:nth-child(odd){grid-column:1/-1}
      .shortcuts button:active{background:var(--wv-muted-fill)}
      .shortcuts button{font:600 14px var(--wv-font);flex-direction:row;gap:8px;justify-content:flex-start;padding:0 10px;background:var(--wv-elevated)}
      .shortcuts button svg{color:var(--wv-primary-light)}
      .shortcuts button.lit svg{color:var(--wv-warning-pale)}
      @media(min-aspect-ratio:5/7){
        :host:has(.shortcuts){height:306px}
        .scenes.shortcuts{top:198px;height:108px}
        :host:has(.shortcuts) .slot{top:136px;height:54px}
        :host:has(.shortcuts) .vals{top:98px}
      }
      @media(prefers-reduced-motion:reduce){.sky i{transition:none}}
      .clock small{font-size:14px;font-weight:400;letter-spacing:0;margin-inline-start:6px}
      .clock small.first{margin-inline-start:0;margin-inline-end:6px}
      .clock small.tight{font-size:13px}
      .date{position:absolute;left:14px;right:6px;top:80px;font-size:14px;color:var(--wv-text)}
      .vals{position:absolute;left:12px;right:12px;top:112px;height:36px;display:flex;gap:12px}
      .v{display:flex;align-items:center;gap:6px;font-size:16px;font-weight:500;color:var(--wv-primary-light)}
      .v.sun{color:var(--wv-warning-pale)}
      .v span{color:var(--wv-text)}
      .slot{position:absolute;left:12px;right:12px;top:152px;height:64px;box-sizing:border-box;border-radius:18px;background:var(--wv-card);border:1px solid var(--wv-card-line);display:flex;align-items:center;gap:10px;padding:0 6px 0 10px}
      .num{width:36px;flex:none;text-align:center;font-size:26px;font-weight:600;color:var(--wv-warm)}
      .badge{width:36px;height:36px;border-radius:18px;flex:none;display:grid;place-items:center;background:rgba(var(--wv-success-rgb),.18);color:var(--wv-success)}
      .badge.warn{background:rgba(var(--wv-warning-rgb),.18);color:var(--wv-warning)}
      .tx{flex:1;min-width:0}
      .tx div{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
      .tx div:first-child{font-size:16px;font-weight:600}
      .tx div:last-child{font-size:13px;color:var(--wv-text-2)}
      .tx .warn{color:var(--wv-warning)!important}
      .pill{position:relative;overflow:hidden;height:44px;padding:0 14px;border-radius:22px;display:flex;align-items:center;gap:6px;font:inherit;font-size:16px;font-weight:600;color:var(--wv-text);background:rgba(var(--wv-neutral-rgb),.16);border:1px solid var(--wv-card-line);flex:none}
      .scenes{position:absolute;left:12px;right:12px;top:224px;height:64px;display:grid;grid-template-columns:repeat(4,1fr);gap:8px}
      .scene{position:relative;overflow:hidden;border-radius:16px;background:var(--wv-card);border:1px solid var(--wv-card-line);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:4px;font-size:13px;font-weight:500;color:var(--wv-text)}
      .scene span{max-width:66px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
      .scene svg,.scene ha-icon{color:var(--wv-text-2)}
      .scene.done{border-color:rgba(var(--wv-success-rgb),.55);background:rgba(var(--wv-success-rgb),.14)}
      .scene.done svg{color:var(--wv-success)}
      .scene.failed span,.scene.failed svg{color:var(--wv-warning)}
      .scene.current{border:1.5px solid var(--wv-primary);background:rgba(var(--wv-primary-rgb),.16)}
      .scene.pending:not(.dim){opacity:.6}
      .scene.dim{opacity:${disabledOpacity};pointer-events:none}
      .scene .bar{position:absolute;left:0;bottom:0;height:4px;width:100%;background:var(--wv-primary);transform-origin:0 0;transform:scaleX(0)}
      .scene[data-holding] .bar{animation:fill ${HOLD_MS}ms linear forwards;will-change:transform}
      @keyframes fill{to{transform:scaleX(1)}}
      [data-pressed]::after{content:"";position:absolute;inset:0;border-radius:inherit;background:var(--wv-pressed);pointer-events:none}
      @media (max-aspect-ratio: 5/7){
        :host{height:100%;display:flex;flex-direction:column;justify-content:center;gap:14px}
        .sky{top:calc(50% - 211px);height:186px}
        .clock,.date,.vals,.slot,.scenes{position:relative;inset:auto;margin:0 12px}
        .clock{line-height:72px}
        .vals{height:auto;margin:4px 12px 0}
        .slot{margin:8px 12px 0;height:64px;flex:none}
        .scenes{margin:0 12px;height:72px;flex:none}
        .scenes.shortcuts{height:120px}
        .clock,.date,.vals,.slot,.scenes{flex-shrink:0}
      }
    `,
  ];

  #lightsOn: string[] = [];
  #open: string[] = [];
  #cache?: Candidates;
  #lastStates?: unknown;
  #aggregateTimer = 0;
  #clockTimer = 0;
  #undo?: { lights: LightSnapshot[]; armedAt: number };
  #undoTimer = 0;
  #done = new Map<string, number>();
  #failedScene = new Map<string, number>();
  #hint = new Map<string, number>();
  #holding?: { id: string; pointer: number; x: number; y: number; timer: number };
  #optimistic?: { add: string[]; remove: Set<string> };
  #modePending?: { option: string; timer: number };
  #modeFailed?: { option: string; until: number };
  #running = new Map<string, number>();
  #clockKey = "";
  #periodFit?: { key: string; tight: boolean };

  static getStubConfig(hass: HomeAssistant): HomeConfig {
    const ids = Object.keys(hass.states);
    return { type: "custom:wallview-home", weather: ids.find((id) => domainOf(id) === "weather"), scenes: ids.filter((id) => domainOf(id) === "scene").slice(0, 4) };
  }

  static getConfigForm() {
    return {
      schema: [
        { name: "weather", selector: { entity: { domain: "weather" } } },
        { name: "temperature", selector: { entity: { domain: "sensor", device_class: "temperature" } } },
        { name: "humidity", selector: { entity: { domain: "sensor", device_class: "humidity" } } },
        { name: "scenes", selector: { entity: { multiple: true, domain: ["scene", "script"] } } },
        { name: "hold_scenes", selector: { entity: { multiple: true, domain: ["scene", "script"] } } },
        { name: "mode", selector: { entity: { domain: "input_select" } } },
      ],
    };
  }

  entities(): readonly string[] {
    const c = this.config;
    return ["sun.sun", c.weather, c.temperature, c.humidity, c.mode, ...(c.scenes ?? [])].filter((id): id is string => !!id);
  }

  protected validate(): void {}

  connectedCallback(): void {
    super.connectedCallback();
    if (!this.managed) this.setActive(true);
    this.addEventListener("pointerdown", this.#holdStart);
    this.addEventListener("pointermove", this.#holdMove);
    this.addEventListener("pointerup", this.#holdEnd);
    this.addEventListener("pointercancel", this.#holdEnd);
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    this.setActive(false);
    window.clearTimeout(this.#undoTimer);
    this.removeEventListener("pointerdown", this.#holdStart);
    this.removeEventListener("pointermove", this.#holdMove);
    this.removeEventListener("pointerup", this.#holdEnd);
    this.removeEventListener("pointercancel", this.#holdEnd);
  }

  setActive(active: boolean): void {
    if (active === this.active) return;
    super.setActive(active);
    window.clearInterval(this.#aggregateTimer);
    window.clearTimeout(this.#clockTimer);
    if (!active) return;
    this.#lastStates = undefined;
    this.#aggregate();
    this.#aggregateTimer = window.setInterval(() => this.#aggregate(), AGGREGATE_MS);
    this.#tick();
  }

  refresh(): void {
    this.#lastStates = undefined;
    this.#aggregate();
    this.requestUpdate();
  }

  get #skipping(): boolean {
    return this.paused || document.hidden;
  }

  get #source(): HomeAssistant | undefined {
    return this.latest ?? this.hass;
  }

  #tick(): void {
    if (!this.#skipping) this.requestUpdate();
    const now = new Date();
    this.#clockTimer = window.setTimeout(() => this.#tick(), 60_000 - (now.getSeconds() * 1000 + now.getMilliseconds()) + 20);
  }

  #aggregate(): void {
    const hass = this.#source;
    if (!hass || hass.states === this.#lastStates || this.#skipping) return;
    this.#lastStates = hass.states;
    if (!this.#cache || this.#cache.entities !== hass.entities || this.#cache.devices !== hass.devices) this.#cache = candidates(hass);
    let on = this.#cache.lights.filter((id) => hass.states[id]?.state === "on" && (!this.config?.lightScope || this.config.lightScope.includes(id)));
    if (this.#optimistic) {
      const { add, remove } = this.#optimistic;
      on = [...new Set([...add, ...on.filter((id) => !remove.has(id))])].sort((a, b) => this.#cache!.lights.indexOf(a) - this.#cache!.lights.indexOf(b));
    }
    const open = this.#cache.open.filter((id) => isOpen(hass.states[id]));
    if (on.join() !== this.#lightsOn.join() || open.join() !== this.#open.join()) {
      this.#lightsOn = on;
      this.#open = open;
      this.requestUpdate();
    }
    if (this.pending?.expected(hass)) this.hass = hass;
    this.#checkMode(hass);
  }

  #checkMode(hass: HomeAssistant): void {
    if (this.#modePending && this.config.mode && hass.states[this.config.mode]?.state === this.#modePending.option) {
      window.clearTimeout(this.#modePending.timer);
      this.#modePending = undefined;
      this.requestUpdate();
    }
  }

  set hass(hass: HomeAssistant | undefined) {
    super.hass = hass;
    if (hass) this.#checkMode(hass);
  }

  get hass(): HomeAssistant | undefined {
    return super.hass;
  }

  #holdStart = (event: PointerEvent): void => {
    const target = event.composedPath().find((n) => n instanceof HTMLElement && n.dataset.hold) as HTMLElement | undefined;
    if (!target || !event.isPrimary || this.disconnected) return;
    const id = target.dataset.hold!;
    const timer = window.setTimeout(() => {
      if (this.#holding?.id !== id) return;
      this.#holding = undefined;
      target.removeAttribute("data-holding");
      this.#runScene(id);
    }, HOLD_MS);
    this.#holding = { id, pointer: event.pointerId, x: event.clientX, y: event.clientY, timer };
    target.toggleAttribute("data-holding", true);
  };

  #holdMove = (event: PointerEvent): void => {
    if (this.#holding && event.pointerId === this.#holding.pointer && Math.hypot(event.clientX - this.#holding.x, event.clientY - this.#holding.y) > 10) this.#holdCancel();
  };

  #holdEnd = (event: PointerEvent): void => {
    const id = this.#holding?.id;
    this.#holdCancel();
    if (id && event.type === "pointerup") this.#flash(this.#hint, id, HINT_MS);
  };

  protected onLongPress(): void {}

  #holdCancel(): void {
    if (!this.#holding) return;
    window.clearTimeout(this.#holding.timer);
    this.renderRoot.querySelector("[data-holding]")?.removeAttribute("data-holding");
    this.#holding = undefined;
  }

  protected settled(): void {
    this.#optimistic = undefined;
    this.#lastStates = undefined;
    this.#aggregate();
  }

  #runScene(id: string): void {
    const hass = this.hass;
    if (!hass || this.disconnected || this.#running.has(id) || hass.states[id]?.state === "unavailable") return;
    const timer = window.setTimeout(() => {
      this.#running.delete(id);
      this.#flash(this.#failedScene, id, 4000);
    }, 5000);
    this.#running.set(id, timer);
    this.requestUpdate();
    hass
      .callService(domainOf(id), "turn_on", {}, { entity_id: id })
      .then(() => {
        if (!this.#running.has(id)) return;
        window.clearTimeout(this.#running.get(id));
        this.#running.delete(id);
        this.#flash(this.#done, id, DONE_MS);
      })
      .catch(() => {
        if (!this.#running.has(id)) return;
        window.clearTimeout(this.#running.get(id));
        this.#running.delete(id);
        this.#flash(this.#failedScene, id, 4000);
      });
  }

  #flash(map: Map<string, number>, id: string, ms: number): void {
    map.set(id, Date.now() + ms);
    window.setTimeout(() => this.requestUpdate(), ms);
    this.requestUpdate();
  }

  protected onTap(target: HTMLElement): void {
    const hass = this.hass;
    if (!hass || this.disconnected || !this.#source?.connected) return;
    const action = target.dataset.press;
    if (action === "off") this.#aggregate();
    if (action === "off" && this.#lightsOn.length) {
      const ids = this.#lightsOn;
      const lightList = snapshot(this.#source ?? hass, ids);
      this.#lightsOn = [];
      this.#optimistic = { add: [], remove: new Set(ids) };
      this.#undo = { lights: lightList, armedAt: Date.now() + UNDO_ARM_MS };
      window.clearTimeout(this.#undoTimer);
      this.#undoTimer = window.setTimeout(() => this.#endUndo(), UNDO_MS);
      window.setTimeout(() => this.requestUpdate(), UNDO_ARM_MS);
      this.command((h) => ids.every((id) => h.states[id]?.state !== "on"), () => hass.callService("light", "turn_off", {}, { entity_id: ids }));
      return;
    }
    if (action === "undo" && this.#undo && Date.now() >= this.#undo.armedAt) {
      const lightList = this.#undo.lights;
      const ids = lightList.map((l) => l.entity_id);
      this.#lightsOn = ids;
      this.#optimistic = { add: ids, remove: new Set() };
      this.#endUndo();
      this.command(
        (h) => ids.every((id) => h.states[id]?.state === "on"),
        () => Promise.all(restoreCalls(lightList).map((call) => hass.callService("light", "turn_on", call.data, { entity_id: call.entity_id }))),
      );
      return;
    }
    if (action?.startsWith("scene:")) {
      const id = action.slice(6);
      if (!(this.config.hold_scenes ?? []).includes(id)) this.#runScene(id);
      return;
    }
    if (action?.startsWith("mode:") && this.config.mode && !this.#modePending && hass.states[this.config.mode]?.state !== "unavailable") {
      const option = action.slice(5);
      const id = this.config.mode;
      const fail = () => {
        if (!this.#modePending) return;
        window.clearTimeout(this.#modePending.timer);
        this.#modePending = undefined;
        this.#modeFailed = { option, until: Date.now() + 4000 };
        window.setTimeout(() => this.requestUpdate(), 4000);
        this.requestUpdate();
      };
      this.#modePending = { option, timer: window.setTimeout(fail, 5000) };
      this.#modeFailed = undefined;
      this.requestUpdate();
      hass.callService("input_select", "select_option", { option }, { entity_id: id }).catch(fail);
    }
  }

  #endUndo(): void {
    window.clearTimeout(this.#undoTimer);
    this.#undo = undefined;
    this.requestUpdate();
  }

  #value(hass: HomeAssistant, id: string | undefined, glyph: IconName) {
    const s = id ? hass.states[id] : undefined;
    if (!s || s.state === "unavailable") return nothing;
    if (domainOf(s.entity_id) === "weather") {
      const temp = s.attributes.temperature;
      if (typeof temp !== "number") return nothing;
      const text = formats.attribute(hass, s.entity_id, "temperature") ?? `${numberFormat(hass.locale.language).format(temp)} ${String(s.attributes.temperature_unit ?? hass.config?.unit_system?.temperature ?? "°C")}`;
      const weatherIcon = WEATHER_ICONS[s.state] ?? "cloudsun";
      return html`<div class="v${weatherIcon === "sun" || weatherIcon === "cloudsun" ? " sun" : ""}">${icon(weatherIcon, 18)}<span>${text}</span></div>`;
    }
    return html`<div class="v">${icon(glyph, 18)}<span>${formats.state(hass, s.entity_id)}</span></div>`;
  }

  #statusSlot(hass: HomeAssistant) {
    const lang = hass.locale.language;
    const source = this.#source ?? hass;
    if (this.showsOffline) return html`<div class="badge warn">${icon("unlink")}</div><div class="tx"><div>${t(lang, "connecting_short")}</div><div>${t(lang, "to_home_assistant")}</div></div>`;
    const openNames = this.#open.filter((id) => source.states[id]).map((id) => entityName(source, source.states[id]));
    if (this.#undo) {
      const armed = Date.now() >= this.#undo.armedAt;
      const ids = this.#undo.lights.map((l) => l.entity_id);
      return html`<div class="badge">${icon("check")}</div><div class="tx"><div>${t(lang, "turned_off")}</div><div>${lights(lang, ids.length)} · ${this.#rooms(source, ids)}</div></div>
        <button class="pill" data-press="undo" ?disabled=${!armed}>${icon("undo", 18)}${t(lang, "undo")}</button>`;
    }
    if (this.#lightsOn.length) {
      const rooms = this.#rooms(source, this.#lightsOn);
      const second = this.failed
        ? html`<div class="warn">${t(lang, "not_responding")}</div>`
        : openNames.length
          ? html`<div><span class="warn">${openNames.join(", ")}</span>${rooms ? ` · ${rooms}` : ""}</div>`
          : html`<div>${rooms}</div>`;
      return html`<div class="num">${this.#lightsOn.length}</div><div class="tx"><div>${lightsOn(lang, this.#lightsOn.length)}</div>${second}</div>
        <button class="pill" data-press="off">${t(lang, "turn_off")}</button>`;
    }
    if (openNames.length) {
      const first = source.states[this.#open[0]];
      const state = formats.state(source, first.entity_id);
      return html`<div class="badge warn">${icon(openIcon(first))}</div><div class="tx"><div class="warn">${openNames[0]}</div><div>${state}${openNames.length > 1 ? ` · ${openNames.slice(1).join(", ")}` : ""}</div></div>`;
    }
    return html`<div class="badge">${icon("check")}</div><div class="tx"><div>${t(lang, "all_lights_off")}</div><div></div></div>`;
  }

  #rooms(hass: HomeAssistant, ids: string[]): string {
    const names = [...new Set(ids.map((id) => areaOf(hass, id)).filter((a): a is string => !!a).map((a) => hass.areas[a]?.name ?? a))];
    return names.join(", ");
  }

  #scenes(hass: HomeAssistant) {
    const lang = hass.locale.language;
    const mode = this.config.mode ? hass.states[this.config.mode] : undefined;
    if (mode) {
      const options = ((mode.attributes.options as string[] | undefined) ?? []).slice(0, 4);
      const shown = this.#modePending?.option ?? mode.state;
      const failedOption = this.#modeFailed && this.#modeFailed.until > Date.now() ? this.#modeFailed.option : undefined;
      const dim = this.showsOffline || mode.state === "unavailable";
      return options.map((option) => {
        const current = shown === option;
        const failed = failedOption === option;
        return html`<div class="scene${current ? " current" : ""}${failed ? " failed" : ""}${dim ? " dim" : ""}${current && this.#modePending ? " pending" : ""}" data-press=${`mode:${option}`}>${icon(failed ? "alert" : "sparkle")}<span>${option}</span></div>`;
      });
    }
    const now = Date.now();
    return (this.config.scenes ?? [])
      .filter((id) => hass.states[id])
      .slice(0, 4)
      .map((id) => {
        const isDone = (this.#done.get(id) ?? 0) > now;
        const failed = (this.#failedScene.get(id) ?? 0) > now;
        const hinted = (this.#hint.get(id) ?? 0) > now;
        const held = (this.config.hold_scenes ?? []).includes(id);
        const userIcon = hass.entities[id]?.icon ?? (hass.states[id].attributes.icon as string | undefined);
        const glyph = isDone ? icon("check") : failed ? icon("alert") : userIcon ? html`<ha-icon .icon=${userIcon} style="--mdc-icon-size: 22px; width: 22px; height: 22px; display: block"></ha-icon>` : icon("sparkle");
        const label = hinted ? t(lang, "hold") : entityName(hass, hass.states[id]);
        const running = this.#running.has(id);
        const dim = this.showsOffline || hass.states[id].state === "unavailable";
        return html`<div class="scene${isDone ? " done" : ""}${failed ? " failed" : ""}${dim ? " dim" : ""}${running ? " pending" : ""}" data-press=${`scene:${id}`} data-hold=${held ? id : nothing}>${glyph}<span>${label}</span>${held ? html`<i class="bar"></i>` : nothing}</div>`;
      });
  }

  #clock(hass: HomeAssistant) {
    const { time, period, periodFirst } = formatTimeParts(hass);
    if (!period) return time;
    this.#clockKey = `${time.length}|${period}`;
    const tight = this.#periodFit?.key === this.#clockKey && this.#periodFit.tight ? " tight" : "";
    return periodFirst ? html`<small class=${`first${tight}`}>${period}</small>${time}` : html`${time}<small class=${tight.trim()}>${period}</small>`;
  }

  protected firstUpdated(): void {
    const measureAgain = () => {
      this.#periodFit = undefined;
      this.requestUpdate();
    };
    void document.fonts?.ready?.then(measureAgain, measureAgain);
  }

  protected updated(): void {
    const clock = this.renderRoot.querySelector<HTMLElement>(".clock");
    if (!clock?.querySelector("small") || !clock.clientWidth || this.#periodFit?.key === this.#clockKey) return;
    const tight = clock.scrollWidth > clock.clientWidth;
    this.#periodFit = { key: this.#clockKey, tight };
    if (tight) this.requestUpdate();
  }

  render() {
    const hass = this.hass;
    if (!hass || !this.config) return nothing;
    const { night, travel, house, effect, weatherUrl } = atmosphere(hass, this.config.weather, this.#lightsOn.length);
    const quick = this.managed ? this.config.shortcuts : undefined;
    const scenes = this.#scenes(hass);
    return html`
      <div class="sky ${night ? "night" : ""}" aria-hidden="true">
        ${!effect || effect === "night" || effect === "partlycloudy" ? html`<i style="transform:translate(${150 + 120 * travel}px,${62 - 30 * Math.sin(Math.PI * travel)}px)"></i>` : nothing}
        <img alt="" src=${house.href}>
        ${effect ? html`<img alt="" src=${weatherUrl}>` : nothing}
      </div>
      <div class="clock">${this.#clock(hass)}</div>
      <div class="date">${formatDate(hass)}</div>
      <div class="vals">${this.#value(hass, this.config.weather, "cloudsun")}${this.#value(hass, this.config.temperature, "thermo")}${this.#value(hass, this.config.humidity, "drop")}</div>
      <div class="slot">${this.#statusSlot(hass)}</div>
      ${quick && !scenes.length ? html`<div class="scenes shortcuts">
        ${quick.map((key,i) => html`<button class=${key === "light" && this.#lightsOn.length ? "scene lit" : "scene"} @click=${() => fire(this, "wallview-jump", { page: i + 1 })}>${icon(key==="light"?"bulbs":key==="cover"?"blinds":"thermo")}${t(hass.locale.language,key)}</button>`)}
        <button class="scene" @click=${() => fire(this,"wallview-index")}>${icon("grid")}${t(hass.locale.language,"rooms")}</button>
      </div>` : html`<div class="scenes">${scenes}</div>`}
    `;
  }
}
