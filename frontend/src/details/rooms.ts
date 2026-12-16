import { css, html, nothing } from "lit";
import { areaOf, inScope } from "../scope";
import { t } from "../i18n";
import { WallViewDetail, type DetailConfig } from "./shared";

export interface RoomEntry {
  page: number;
  name: string;
  area?: string;
}

export interface RoomsConfig extends DetailConfig {
  rooms: RoomEntry[];
  scope?: ReadonlyMap<string, string>;
  current: number;
}

export class WallViewRoomsDetail extends WallViewDetail<RoomsConfig> {
  static styles = [
    ...WallViewDetail.styles,
    css`
      .grid{position:absolute;left:12px;right:12px;top:56px;bottom:0;overflow-y:auto;overscroll-behavior:contain;scrollbar-width:none;touch-action:pan-y;will-change:transform;display:grid;grid-template-columns:1fr 1fr;grid-auto-rows:52px;gap:8px;align-content:start;padding-bottom:12px}
      .grid::-webkit-scrollbar{display:none}
      .room{position:relative;overflow:hidden;border-radius:16px;background:var(--wv-card);border:1px solid var(--wv-card-line);display:flex;align-items:center;gap:8px;padding:0 10px 0 12px;min-width:0}
      .room.cur{border:1.5px solid var(--wv-primary);background:rgba(var(--wv-primary-rgb),.16)}
      .n{flex:1;min-width:0;font-size:16px;font-weight:500;line-height:19px;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
      .c{flex:none;min-width:26px;height:26px;padding:0 7px;box-sizing:border-box;border-radius:13px;display:grid;place-items:center;font-size:14px;font-weight:700;background:rgba(var(--wv-warm-rgb),.22);color:var(--wv-warm)}
    `,
  ];

  aggregate = true;

  setConfig(config: RoomsConfig): void {
    this.config = config;
    this.requestUpdate();
  }

  entities(): readonly string[] {
    return [];
  }

  protected onPress(action: string): void {
    if (!action.startsWith("page:")) return;
    this.dispatchEvent(new CustomEvent("wallview-jump", { bubbles: true, composed: true, detail: { page: Number(action.slice(5)) } }));
  }

  render() {
    const hass = this.hass;
    if (!hass || !this.config) return nothing;
    const lang = hass.locale?.language;
    const { scope } = this.config;
    const byArea = new Map<string, number>();
    let total = 0;
    for (const id of scope?.keys() ?? Object.keys(hass.entities)) {
      if (!id.startsWith("light.") || hass.states[id]?.state !== "on" || !inScope(hass, id, scope)) continue;
      const area = areaOf(hass, id);
      total++;
      if (area) byArea.set(area, (byArea.get(area) ?? 0) + 1);
    }
    return html`<div class="wv-bg" style="position:absolute;inset:0"></div>
      ${this.bar(t(lang, "rooms"), "", nothing, "close")}
      <div class="grid">
        ${this.config.rooms.map((room) => {
          const count = room.area ? (byArea.get(room.area) ?? 0) : total;
          return html`<div class="room${room.page === this.config.current ? " cur" : ""}" data-press=${`page:${room.page}`} data-nav><div class="n">${room.name}</div>${count ? html`<div class="c">${count}</div>` : nothing}</div>`;
        })}
      </div>`;
  }
}
