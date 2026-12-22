import { html, nothing } from "lit";
import { domainOf, type HomeAssistant } from "../hass";
import { t, type StringKey } from "../i18n";
import { icon } from "../icons";
import { inScope } from "../scope";
import { visible } from "../visibility";
import { isStrip } from "../names";
import type { CardConfig } from "../strategy";
import { tileStyles, tokens } from "../tokens";
import { WallViewCard } from "./base";
import { tileKind } from "./tile";

export interface GroupConfig extends CardConfig {
  entities: string[];
  room?: string;
  kind?: "other_lights" | "blinds";
  name?: string;
}

const LIT = (state: string | undefined): boolean => state === "on";
const OPEN = (state: string | undefined): boolean => state === "open" || state === "opening" || state === "closing";

const groupDomain = (entities: string[]) => {
  const domain = domainOf(entities[0] ?? "");
  return entities.every(id => domainOf(id) === domain) ? domain : undefined;
};

const coverFeatures = { open: 1, close: 2, stop: 8 };

const blindFeatures = (hass: HomeAssistant, id: string): number => {
  const s = hass.states[id];
  const features = s.attributes.supported_features;
  return tileKind(s) === "blinds" && s.attributes.entity_id == null && hass.entities[id]?.platform !== "group"
    && (OPEN(s.state) || s.state === "closed") && typeof features === "number" && Number.isInteger(features)
    && features > 0 ? features : 0;
};

const coverTargets = (hass: HomeAssistant, ids: string[], action: keyof typeof coverFeatures) =>
  ids.filter(id => blindFeatures(hass, id) & coverFeatures[action]);

export const groupTargets = (hass: HomeAssistant, entities: string[]): { service: "turn_on" | "turn_off"; targets: string[] } => {
  const domain = groupDomain(entities);
  const present = [...new Set(entities)].filter(id => {
    const s = hass.states[id];
    return domain && s?.entity_id === id && tileKind(s) === "toggle" && (s.state === "on" || s.state === "off");
  });
  if (present.some((id) => LIT(hass.states[id].state))) return { service: "turn_off", targets: present.filter((id) => LIT(hass.states[id].state)) };
  const main = present.filter((id) => domain !== "light" || !isStrip(hass, id));
  return { service: "turn_on", targets: main.length ? main : present };
};

const MOVING = (state: string | undefined): boolean => state === "opening" || state === "closing";

export const coversDone = (action: string, states: (string | undefined)[]): boolean => {
  if (action === "stop") return !states.some(MOVING);
  const moving = action === "open" ? "opening" : "closing";
  const end = action === "open" ? "open" : "closed";
  return states.some((s) => s === moving) || states.every((s) => s === end);
};

export class WallViewGroup extends WallViewCard<GroupConfig, number | string> {
  static styles = [tokens, tileStyles];

  static getStubConfig(hass: HomeAssistant): GroupConfig {
    const lights = Object.keys(hass.states).filter((id) => domainOf(id) === "light").slice(0, 3);
    return { type: "custom:wallview-group", entities: lights.length ? lights : Object.keys(hass.states).slice(0, 2) };
  }

  static getConfigForm() {
    return {
      schema: [
        { name: "entities", required: true, selector: { entity: { multiple: true } } },
        { name: "name", selector: { text: {} } },
      ],
    };
  }

  entities(): readonly string[] {
    return this.config.entities;
  }

  protected validate(config: GroupConfig): void {
    if (!Array.isArray(config.entities) || !config.entities.length) throw new Error("entities are required");
  }

  get #blinds(): boolean {
    return groupDomain(this.config.entities) === "cover";
  }

  #members(hass: HomeAssistant) {
    const { entities, room } = this.config;
    return [...new Set(entities)].filter(id => hass.states[id]?.entity_id === id && (room == null || inScope(hass, id, room)));
  }

  get #source() {
    const hass = this.latest ?? this.hass;
    if (!hass?.connected || this.showsOffline || (this.config.visibility && !visible(hass, this.config.visibility))) return;
    return hass;
  }

  pressKey() {
    const hass = this.#source;
    if (!hass) return false;
    return JSON.stringify([this.config.entities, this.config.room, this.#members(hass).map(id => {
      const s = hass.states[id];
      return [id, s.state, domainOf(id) === "light" ? isStrip(hass, id) : blindFeatures(hass, id)];
    })]);
  }

  protected onTap(target: HTMLElement): void {
    const hass = this.#source;
    if (!hass || target.hasAttribute("disabled")) return;
    const action = target.dataset.press;
    const members = this.#members(hass);
    if (this.#blinds) {
      if (action === "open" || action === "close" || action === "stop") {
        const ids = coverTargets(hass, members, action);
        if (!ids.length) return;
        const service = action === "stop" ? "stop_cover" : `${action}_cover`;
        const shown = action === "stop" ? "idle" : action === "open" ? "opening" : "closing";
        this.command((h) => coversDone(action, ids.map((id) => h.states[id]?.state)), () => hass.callService("cover", service, {}, { entity_id: ids }), shown);
        return;
      }
      return this.openDetails();
    }
    if (action === "more") return this.openDetails();
    if (action !== "body") return;
    const domain = groupDomain(this.config.entities);
    if (!domain) return this.openDetails();
    const { service, targets } = groupTargets(hass, members);
    if (!targets.length) return this.openDetails();
    const wantOn = service === "turn_on";
    const shown = members.filter((id) => LIT(hass.states[id].state)).length + (wantOn ? targets.length : -targets.length);
    this.command((h) => targets.every((id) => LIT(h.states[id]?.state) === wantOn), () => hass.callService(domain, service, {}, { entity_id: targets }), shown);
  }

  #blindsTile(hass: HomeAssistant, name: string) {
    const lang = hass.locale?.language;
    const members = this.#members(hass);
    const moving = (state: string) => members.some(id => hass.states[id].state === state && blindFeatures(hass, id));
    const disabled = (direction: "open" | "close", moving: boolean) =>
      this.showsOffline || !this.stopArmed(direction, moving) || !coverTargets(hass, members, moving ? "stop" : direction).length;
    const open = members.filter(id => OPEN(hass.states[id].state)).length;
    const shown = typeof this.pending?.shown === "string" ? this.pending.shown : undefined;
    const opening = shown ? shown === "opening" : moving("opening");
    const closing = shown ? shown === "closing" : moving("closing");
    const text = closing ? t(lang, "closing") : opening ? t(lang, "opening") : `${t(lang, open ? "open_count" : "closed_all")}${open ? ` ${open} / ${members.length}` : ""}`;
    const line = this.failed
      ? html`<div class="l2 warn">${icon("alert", 16)}${t(lang, "not_responding")}</div>`
      : html`<div class="l2${this.pending ? " pending" : ""}">${text}</div>`;
    return html`<div class="tile ${open ? "blue" : ""}" data-press=${this.disconnected ? nothing : "body"} data-long>
      <div class="hd">${icon("blinds", 18)}<div class="name">${name}</div></div>
      ${line}
      <div class="btns">
        <button data-press=${opening ? "stop" : "open"} class=${opening ? "stop" : ""} ?disabled=${disabled("open", opening)} aria-label="open">${icon(opening ? "stopf" : "up", opening ? 18 : 22)}</button>
        <button data-press=${closing ? "stop" : "close"} class=${closing ? "stop" : ""} ?disabled=${disabled("close", closing)} aria-label="close">${icon(closing ? "stopf" : "down", closing ? 18 : 22)}</button>
      </div>
    </div>`;
  }

  updated(): void {
    this.toggleAttribute("compact", this.compact);
  }

  render() {
    const hass = this.hass;
    if (!hass || !this.config) return nothing;
    const lang = hass.locale?.language;
    const name = this.config.name ?? t(lang, (this.config.kind ?? (this.#blinds ? "blinds" : "other_lights")) as StringKey);
    if (this.#blinds && !this.compact) return this.#blindsTile(hass, name);
    const members = this.#members(hass);
    const on = typeof this.pending?.shown === "number" ? this.pending.shown : members.filter((id) => LIT(hass.states[id].state)).length;
    const tone = on > 0 ? (this.#blinds ? "blue" : "warm") : "";
    const pending = this.pending ? " pending" : "";
    const value = this.failed
      ? html`<div class="val warn">${icon("alert", 18)}${t(lang, "not_responding")}</div>`
      : on > 0
        ? html`<div class="val${pending}">${on} ${t(lang, "tile_on")}<small> / ${members.length}</small></div>`
        : html`<div class="val txt${pending}">${t(lang, "off")}</div>`;
    if (this.compact) {
      return html`<div class="tile compact ${tone}" data-press=${this.disconnected ? nothing : "body"} data-long>
        <div class="ico">${icon(this.#blinds ? "blinds" : "bulbs", 18)}</div><div class="txt"><div class="name">${name}</div>${value}</div>
      </div>`;
    }
    return html`<div class="tile ${tone}" data-press=${this.disconnected ? nothing : "body"} data-long>
      <div class="ico">${icon("bulbs")}</div>
      <div class="more" data-press="more"><span>${icon("more", 18)}</span></div>
      <div class="name">${name}</div>
      ${value}
    </div>`;
  }
}
