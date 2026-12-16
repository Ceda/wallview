import { css, html, nothing, type PropertyValues } from "lit";
import { numberFormat, percent } from "../fmt";
import { domainOf, type HomeAssistant } from "../hass";
import { t, type StringKey } from "../i18n";
import { icon } from "../icons";
import { entityName, isStrip } from "../names";
import { hasDetails } from "../cards/tile";
import { FormatCache } from "../updates";
import { inScope } from "../scope";
import { disabledOpacity } from "../tokens";
import { bulkActions, type BulkRange } from "./bulk";
import { hueColour } from "./colour";
import { CONFIRM_MS, FAILED_SHOWN_MS, SLOP, WallViewDetail, type DetailConfig } from "./shared";

export interface ListConfig extends DetailConfig {
  scope?: string | ReadonlyMap<string, string>;
  latest?: () => HomeAssistant | undefined;
  kind?: string;
  allowLocks?: boolean;
}

export class WallViewListDetail extends WallViewDetail<ListConfig> {
  static styles = [
    ...WallViewDetail.styles,
    css`
      .list{position:absolute;left:0;right:0;top:56px;bottom:12px;overflow-y:auto;overscroll-behavior:contain;scrollbar-width:none;touch-action:pan-y;will-change:transform}
      .list::-webkit-scrollbar{display:none}
      .r{position:relative;border-radius:16px;margin:0 12px 8px;background:var(--wv-elevated);min-height:60px;display:flex;align-items:center;gap:12px;padding:0 0 0 14px;border-top:1px solid rgba(var(--wv-border-rgb),.6)}
      .r.unavailable{opacity:${disabledOpacity};pointer-events:none}
      .r.unavailable .pending{opacity:1}
      .r:first-child{border-top:none}
      .ico{width:36px;height:36px;border-radius:18px;display:grid;place-items:center;background:rgba(var(--wv-neutral-rgb),.14);color:var(--wv-text-2);flex:none}
      .r.on .ico{background:rgba(var(--wv-warm-rgb),.24);color:var(--wv-warm)}
      .r.blue .ico{background:rgba(var(--wv-primary-rgb),.24);color:var(--wv-primary-light)}
      .g{flex:1;min-width:0}
      .n{font-size:16px;font-weight:500;display:flex;padding-right:6px;white-space:pre;overflow:hidden}
      .s{font-size:13px;color:var(--wv-text-2)}
      .r.on .s{color:var(--wv-warning-pale)}
      .r .s.warn{color:var(--wv-warning)}
      .mz{width:48px;height:60px;display:grid;place-items:center;color:var(--wv-text-2);flex:none;border-left:1px solid rgba(var(--wv-border-rgb),.6);position:relative}
      .n.full{display:block;white-space:normal;overflow-wrap:anywhere;padding-block:4px}
      .n span{overflow:hidden;text-overflow:ellipsis}
      .n strong{flex:none;font-weight:inherit}
      .round.jump{display:flex;justify-content:center;background:var(--wv-card);border:1px solid var(--wv-card-line);width:auto;min-width:52px;padding:0 10px;font-size:16px;gap:6px}
      .jump:before{order:1;content:"";width:8px;height:8px;border:solid currentColor;border-width:0 2px 2px 0;transform:rotate(45deg) translateY(-2px)}
      .note{font-size:13px;text-align:center;color:var(--wv-text-2);margin:0 12px 6px}
      .shade section{display:grid;gap:6px}
      .shade{display:grid;grid-template-columns:144px 1fr;gap:4px 8px;margin:0 12px 8px;align-items:center}
      .shade .bulk{margin:0}
      .shade .bulk:first-of-type{flex-direction:column}
      .shade .bulk button{flex:auto}
      .range{margin:0 12px 8px}
      .shade .range{display:flex;flex-direction:column-reverse;margin:0;gap:4px}
      .read{display:flex;justify-content:space-between;align-items:center;font-size:16px}
      .shade .read{font-size:13px}.shade .read b{font-size:17px}
      .read b{font-size:22px}
      .trk,.win{position:relative;overflow:hidden;border-radius:16px}
      .trk{height:44px;background:var(--wv-elevated);touch-action:pan-y}
      .win{height:170px;background:var(--outside,linear-gradient(var(--wv-surface),var(--wv-primary)));touch-action:pan-y;box-shadow:0 0 0 2px var(--wv-card-line)}
      .trk:before,.win:before,.trk:after,.grip:after{content:"";position:absolute}
      .win:before{inset:0 0 var(--level);background:repeating-linear-gradient(var(--wv-text-2) 0 7px,var(--wv-neutral) 7px 9px)}
      .win.mixed:before{bottom:0;clip-path:polygon(0 0,100% 0,100% calc(100% - var(--low)),50% calc(100% - var(--low)),50% calc(100% - var(--high)),0 calc(100% - var(--high)))}
      .grip{position:absolute;left:28px;right:28px;height:44px;bottom:clamp(0px,calc(var(--level) - 22px),100% - 44px);touch-action:none;display:grid;place-items:center}
      .grip:after{width:52px;height:6px;border-radius:16px;background:var(--wv-text);box-shadow:0 0 0 6px rgba(var(--wv-surface-rgb),.7)}
      .shade .note{margin:0;grid-column:1/-1}
      .trk:before{inset:0 auto 0 0;width:var(--level);background:var(--wv-primary)}
      .trk:after{top:6px;bottom:6px;width:6px;left:clamp(4px,calc(var(--level) - 3px),100% - 10px);background:var(--wv-text)}
      .trk.mixed:before{display:none}
      .trk.mixed{background:linear-gradient(90deg,var(--wv-elevated),rgba(var(--wv-primary-rgb),.45))}
      .bulk{display:flex;gap:6px;margin:0 12px 8px}
      .bulk button{flex:1;min-width:0;padding:0;background:rgba(var(--wv-primary-rgb),.16);font:inherit;font-size:15px}
      .bulk [data-press="all-on"]{color:var(--wv-warm);background:rgba(var(--wv-warm-rgb),.18)}
      .bulk.colours{gap:2px}
      .bulk .swatch{flex-direction:column;gap:1px;font-size:10.5px;border-radius:16px}
      .bulk i{width:20px;height:20px;border-radius:50%}
    `,
  ];

  #pending = new Map<string, { state: string; timer: number }>();
  #failed = new Map<string, number>();
  #pressed?: string;
  #range?: BulkRange;
  #requested?: { value: number; token: object };
  #mixed = "";
  #interrupt = (e: PointerEvent) => {
    this.flushPending();
    if (e.isPrimary && e.composedPath().includes(this)) e.stopPropagation();
  };
  #drag?: { pointer: number; x: number; y: number; scroll: number; range: BulkRange; value?: number };
  #sent = new Map<string, object>();
  #format = new FormatCache();

  entities(): readonly string[] {
    return this.config.entities ?? [];
  }

  setConfig(config: ListConfig) {
    this.flushPending();
    super.setConfig(config);
  }

  protected resetState(): void {
    super.resetState();
    this.#sent.clear();
    for (const p of this.#pending.values()) window.clearTimeout(p.timer);
    for (const timer of this.#failed.values()) window.clearTimeout(timer);
    this.#pending.clear();
    this.#failed.clear();
  }

  #expectRow(id: string, state: string): void {
    window.clearTimeout(this.#pending.get(id)?.timer);
    const timer = window.setTimeout(() => this.#markFailed(id), CONFIRM_MS);
    this.#pending.set(id, { state, timer });
  }

  protected activeChanged(): void {
    this.flushPending();
  }

  get offline() {
    return super.offline;
  }

  set offline(value: boolean) {
    if (value) this.flushPending();
    super.offline = value;
  }

  protected flushPending(): void {
    this.#pressed = undefined;
    if (this.#drag) {
      window.removeEventListener("pointerdown", this.#interrupt, true);
      this.#drag = undefined;
      this.requestUpdate();
    }
  }

  get #blocked() {
    return !this.hass || this.disconnected || this.offline || (this.overlay && !this.active);
  }

  get #source() {
    return this.config.latest ? this.config.latest() : this.hass;
  }

  #members(hass: HomeAssistant, ids = this.entities()) {
    return ids.filter(id => inScope(hass, id, this.config.scope));
  }

  #bulk(hass = this.hass!) {
    return bulkActions(hass, this.#members(hass), this.#pending);
  }

  #move(e: PointerEvent) {
    const d = this.#drag;
    if (!d) return;
    if (d.pointer !== e.pointerId || !e.isPrimary) return this.flushPending();
    const element = e.currentTarget as HTMLElement;
    const vertical = this.#blinds;
    const dx = Math.abs(e.clientX - d.x);
    const dy = Math.abs(e.clientY - d.y);
    if (this.#blocked || !element.isConnected || element.closest(".list")!.scrollTop !== d.scroll) return this.flushPending();
    const along = vertical ? dy : dx;
    const across = vertical ? dx : dy;
    if (Math.hypot(dx, dy) > SLOP) {
      if (along <= SLOP || along < 2 * across) return this.flushPending();
    } else if (vertical || e.type !== "pointerup") {
      if (e.type === "pointerup") this.flushPending();
      return;
    }
    const rect = element.getBoundingClientRect();
    const ratio = vertical ? 1 - (e.clientY - rect.top) / rect.height : (e.clientX - rect.left) / rect.width;
    if (!Number.isFinite(ratio)) return this.flushPending();
    const values = d.range.values;
    d.value = values[Math.round(Math.max(0, Math.min(1, ratio)) * (values.length - 1))];
    if (e.type !== "pointerup") {
      this.#paint();
      return;
    }
    this.flushPending();
    const hass = this.#source;
    if (!hass?.connected) return;
    const r = this.#bulk(hass).range;
    if (!r || r.signature !== d.range.signature) return;
    const off = r.field === "brightness_pct" && !d.value;
    this.#send(hass, off ? "turn_off" : r.service, off ? {} : { [r.field]: d.value }, r.ids, false, d.value);
  }

  updated() {
    this.#paint();
  }

  #paint() {
    const r = this.#range;
    if (!r) return;
    const element = this.renderRoot.querySelector<HTMLElement>('[role="slider"]')!;
    const value = this.#drag?.value ?? (this.expect.has("range") ? this.#requested?.value : r.current);
    const first = r.values[0], last = r.values[r.values.length - 1];
    const level = value === undefined ? 50 : (value - first) * 100 / (last - first);
    const read = value === undefined ? this.#mixed : numberFormat(this.hass!.locale?.language).format(value) + r.unit;
    element.style.setProperty("--level", level + "%");
    element.style.setProperty("--low", (r.low ?? 50) + "%");
    element.style.setProperty("--high", (r.high ?? 50) + "%");
    element.classList.toggle("mixed", value === undefined);
    element.setAttribute("aria-valuetext", read);
    if (value === undefined) element.removeAttribute("aria-valuenow");
    else element.setAttribute("aria-valuenow", String(value));
    this.renderRoot.querySelector(".read b")!.textContent = read + (this.expect.has("range") && this.#drag?.value === undefined ? "…" : "");
  }

  #control(r: BulkRange) {
    return html`<div class="range">
      <span class="read">${r.label} · ${r.ids.length}<b></b></span>
      <div class=${this.#blinds ? "win" : "trk"}
        role="slider" aria-label=${r.label} aria-orientation=${this.#blinds ? "vertical" : "horizontal"} aria-valuemin=${r.values[0]} aria-valuemax=${r.values.at(-1)}
        @pointerdown=${(e: PointerEvent) => {
          if (!e.isPrimary || e.button !== 0 || this.#blocked || this.#drag) return;
          const element = e.currentTarget as HTMLElement;
          if (this.#blinds && e.target === element) return;
          element.setPointerCapture(e.pointerId);
          window.addEventListener("pointerdown", this.#interrupt, true);
          this.#drag = { pointer: e.pointerId, x: e.clientX, y: e.clientY, scroll: element.closest(".list")!.scrollTop, range: r };
        }} @pointermove=${this.#move} @pointerup=${this.#move} @pointercancel=${this.flushPending} @lostpointercapture=${this.flushPending}>${this.#blinds ? html`<div class="grip"></div>` : nothing}</div>
    </div>`;
  }

  #markFailed(id: string): void {
    this.#sent.delete(id);
    window.clearTimeout(this.#failed.get(id));
    window.clearTimeout(this.#pending.get(id)?.timer);
    this.#pending.delete(id);
    this.#failed.set(
      id,
      window.setTimeout(() => {
        this.#failed.delete(id);
        this.requestUpdate();
      }, FAILED_SHOWN_MS),
    );
    this.requestUpdate();
  }

  get #climate(): boolean {
    return domainOf(this.config.entities?.[0] ?? "") === "climate";
  }

  get #blinds(): boolean {
    return domainOf((this.config.entities ?? [])[0] ?? "") === "cover";
  }

  #send(hass: HomeAssistant, service: string, data: Record<string, unknown>, ids: string[], single = false, value?: number): void {
    const domain = domainOf(ids[0]);
    const token = {};
    const range = this.#range;
    const requested = value ?? (range && data[range.field]);
    if (range && ids.some(id => range.ids.includes(id))) this.expect.drop("range");
    if (range && typeof requested === "number" && ids.length === range.ids.length) {
      this.#requested = { value: requested, token };
      this.expect.set("range", h => {
        const next = this.#bulk(h).range;
        return next?.signature !== range.signature || next.current === requested;
      }, domain === "cover" ? 60000 : CONFIRM_MS);
    }
    for (const id of ids) {
      this.#sent.set(id, token);
      window.clearTimeout(this.#failed.get(id));
      this.#failed.delete(id);
      if (domain === "light" && (!Object.keys(data).length || this.#pending.has(id) || hass.states[id].state !== "on")) this.#expectRow(id, service === "turn_on" ? "on" : "off");
    }
    hass.callService(domain, service, data, { entity_id: single ? ids[0] : ids }).catch(() => {
      for (const id of ids) if (this.#sent.get(id) === token) {
        if (this.#requested?.token === token) this.expect.fail("range");
        this.#markFailed(id);
      }
    });
    this.requestUpdate();
  }

  pressKey(target: HTMLElement) {
    const action = target.dataset.press!;
    if (!action.startsWith("row:")) return action;
    const id = action.slice(4);
    const h = this.#source;
    return h?.connected && inScope(h, id, this.config.scope) ? this.#pending.get(id)?.state ?? h.states[id].state : false;
  }

  protected onPress(action: string, target?: HTMLElement): void {
    if (action === "devices") {
      const row = this.renderRoot.querySelector<HTMLElement>(".r");
      if (row) row.parentElement!.scrollTop = row.offsetTop;
      return;
    }
    const hass = this.#source;
    if (!hass?.connected || this.#blocked) return;
    if (!action.startsWith("row:") && !action.startsWith("more:")) {
      const command = this.#bulk(hass).rows.flat().find(b => b.key === action);
      if (!command || (target && (!target.isConnected || this.#pressed !== action + command.ids.join()))) return;
      this.#pressed = undefined;
      this.#send(hass, command.service, command.data, command.ids);
      return;
    }
    const id = action.slice(action.indexOf(":") + 1);
    if (!this.entities().includes(id) || !inScope(hass, id, this.config.scope)) return;
    const domain = domainOf(id);
    const s = hass.states[id];
    if (domain === "lock" && (this.config.allowLocks !== true || !this.config.latest || s.attributes.code_format || !["locked", "unlocked"].includes(s.state))) return;
    if (action.startsWith("more:") || domain === "cover" || domain === "climate" || domain === "lock" || domain === "media_player") {
      this.dispatchEvent(new CustomEvent("wallview-details", { bubbles: true, composed: true, cancelable: true, detail: { config: { type: "custom:wallview-tile", entity: id }, areaName: this.config.area } }));
      return;
    }
    if (domain === "light" && ["on", "off"].includes(s.state)) {
      const next = (this.#pending.get(id)?.state ?? s.state) === "on" ? "off" : "on";
      this.#send(hass, next === "on" ? "turn_on" : "turn_off", {}, [id], true);
    }
  }

  protected willUpdate(changed: PropertyValues): void {
    super.willUpdate(changed);
    const hass = this.hass;
    if (this.#blocked) this.flushPending();
    if (!hass) return;
    for (const [id, p] of this.#pending) {
      if (hass.states[id]?.state === p.state) {
        this.#sent.delete(id);
        window.clearTimeout(p.timer);
        this.#pending.delete(id);
      }
    }
  }

  #line(hass: HomeAssistant, id: string, state: string): string {
    const lang = hass.locale?.language;
    if (this.#failed.has(id)) return t(lang, "not_responding");
    const s = hass.states[id];
    if (domainOf(id) === "climate" && typeof s.attributes.temperature === "number") return `${this.#format.state(hass, id)} · ${numberFormat(lang).format(s.attributes.temperature)}°${hass.config.unit_system?.temperature === "°F" ? "F" : "C"}`;
    if (state === "on" && typeof s.attributes.brightness === "number") return percent(hass, (s.attributes.brightness / 255) * 100);
    if (domainOf(id) === "cover" && typeof s.attributes.current_position === "number") return `${this.#format.state(hass, id)} · ${percent(hass, s.attributes.current_position)}`;
    if (state !== s.state) return t(lang, state === "on" ? "on" : "off");
    return this.#format.state(hass, id);
  }

  protected get unavailable(): boolean {
    return false;
  }

  render() {
    const hass = this.hass;
    this.#range = undefined;
    if (!hass || !this.config) return nothing;
    const lang = hass.locale?.language;
    const { rows, range, mixed, drag, note } = this.#bulk();
    this.#mixed = mixed;
    this.#range = range;
    if (this.#drag && range?.signature !== this.#drag.range.signature) this.flushPending();
    const ids = this.#members(hass);
    const stop = rows.find(row => row[0].key === "stop")?.[0];
    const colour = rows.find(row => row[0].hue !== undefined)?.[0];
    const labels = ids.map(id => entityName(hass, hass.states[id], this.config.area));
    const keys = labels.map(label => label.slice(0, 5) + label.slice(-7));
    const counts = new Map<string, number>();
    for (const key of keys) counts.set(key, (counts.get(key) ?? 0) + 1);
    const on = ids.filter((id) => (this.#pending.get(id)?.state ?? hass.states[id].state) === "on").length;
    const name = this.config.name ?? t(lang, (this.config.kind ?? (this.#blinds ? "blinds" : this.#climate ? "climate" : "other_lights")) as StringKey);
    const subtitle = this.#blinds || this.#climate ? (this.config.area ?? "") : [`${on} / ${ids.length} ${t(lang, "lights_on_short")}`, this.config.area].filter(Boolean).join(" · ");
    return html`<div class="wv-bg" style="position:absolute;inset:0"></div>
      ${this.bar(name, [this.config.name && t(lang, this.#blinds ? "blinds" : this.#climate ? "climate" : "light"), subtitle].filter(Boolean).join(" · "),
        html`<button class="jump round" data-press="devices" data-nav>${ids.length}</button>`)}
      <div class="list" @scroll=${this.flushPending}>
        <div class=${this.#blinds && range ? "shade" : ""}>
        ${note ? html`<div class="note">${note}</div>` : nothing}
        ${range ? this.#control(range) : nothing}
        <section>
        ${rows.map(row => html`
          ${row[0].hue !== undefined ? html`<div class="note">${t(lang, "colour")} · ${row[0].ids.length}</div>` : nothing}
          <div class=${row[0].hue === undefined ? "bulk" : "bulk colours"}>
          ${row.map(b => html`<button class=${b.hue === undefined ? "chip" : "chip swatch"} data-press=${b.key} aria-label=${b.label + " · " + b.ids.length} ?disabled=${this.disconnected || this.offline}
            @pointerdown=${(e: PointerEvent) => {
              const h = this.#source;
              if (e.isPrimary && !this.#blocked) this.#pressed = h && b.key + this.#members(h, b.ids).join();
            }}>
            ${b.hue === undefined ? b.label + (b.key === "stop" || b.key.startsWith("all-") || !range ? " · " + b.ids.length : "") : html`<i style="background:${hueColour(b.hue, 58)}"></i>${b.label}`}
          </button>`)}
        </div>`)}
        </section>
        ${this.#blinds && range ? html`<div class="note">${drag}</div>` : nothing}
        </div>
        ${ids.map((id, i) => {
          const s = hass.states[id];
          const state = this.#pending.get(id)?.state ?? s.state;
          const lit = state === "on";
          const domain = domainOf(id);
          const details = domain === "light" && hasDetails(s);
          const full = counts.get(keys[i])! > 1;
          const capabilities = [
            !this.#climate && range?.ids.includes(id) && range.label,
            stop?.ids.includes(id) && stop.label,
            colour?.ids.includes(id) && t(lang, "colour"),
          ].filter(Boolean);
          const line = [this.#line(hass, id, state), ...capabilities].join(" · ");
          const label = Array.from(labels[i]);
          const suffix = label.length > 14 ? label.splice(-7).join("") : "";
          const glyph = domain === "climate" ? "thermo" : domain === "lock" ? "lock" : domain === "cover" ? "blinds" : isStrip(hass, id) ? "strip" : "bulb";
          return html`<div class="r${lit ? " on" : ""}${domain === "cover" && state !== "closed" ? " blue" : ""}${s.state === "unavailable" ? " unavailable" : ""}" data-press=${`row:${id}`}>
            <div class="ico">${icon(state === "unavailable" ? "offc" : glyph, 18)}</div>
            <div class="g">${full
              ? html`<div class="n full">${labels[i]}${labels.indexOf(labels[i]) !== labels.lastIndexOf(labels[i]) ? " · " + id : ""}</div>`
              : html`<div class="n"><span>${label.join("")}</span><strong>${suffix}</strong></div>`}<div class="s${this.#pending.has(id) ? " pending" : ""}${this.#failed.has(id) ? " warn" : ""}">${line}</div></div>
            ${details ? html`<div class="mz" data-press=${`more:${id}`}>${icon("more", 18)}</div>` : nothing}
          </div>`;
        })}
      </div>`;
  }
}
