import { html } from "lit";
import { domainOf, type HomeAssistant } from "./hass";
import { t } from "./i18n";
import type { ViewConfig } from "./strategy";

const sections = ["light", "cover", "climate"] as const;
type Section = typeof sections[number];
type Room = { area: string; name: string; ids: string[]; art: number };
export type Directory = ViewConfig & { section: Section; rooms: Room[] };

const roomArt = (name: string, icon?: string | null) =>
  Math.max(0, [/sofa|living|obýv|salon/, /closet|wardrobe|šatn/, /kitchen|kuch|cuisine/, /office|pracovn|bureau/, /nursery|child|děts/, /bath|koup|bain/, /hall|chod|entr/, /bed|lož|chambre/].findIndex(pattern => pattern.test((name + " " + icon).toLowerCase())));

export function directories(views: ViewConfig[], hass: HomeAssistant): Directory[] {
  const result: Directory[] = [];
  for (const section of sections) {
    const rooms = new Map<string, Room>();
    for (const view of views) {
      const area = view.area;
      if (!area) continue;
      for (const card of view.cards) {
        for (const id of (card.entities as string[] | undefined) ?? [String(card.entity)]) {
          if (domainOf(id) !== section) continue;
          const state = hass.states[id];
          if (!state || (section === "light" && Array.isArray(state.attributes.entity_id)) || (section === "cover" && ["door", "gate", "garage"].includes(String(state.attributes.device_class)))) continue;
          if (!rooms.has(area)) rooms.set(area, { area, name: view.title, ids: [], art: roomArt(view.title, hass.areas[area]?.icon) });
          rooms.get(area)!.ids.push(id);
        }
      }
    }
    if (rooms.size) result.push({ section, rooms: [...rooms.values()], title: t(hass.locale.language, section), path: section, type: "", cards: [] });
  }
  return result;
}

const lit = (hass: HomeAssistant, room: Room) => room.ids.filter(id => hass.states[id]?.state === "on").length;

export function orderRooms(hass: HomeAssistant, view: Directory) {
  if (view.section !== "light") return view.rooms;
  const recent = (room: Room) => Math.max(0, ...room.ids.map(id => Date.parse(hass.states[id]?.last_changed ?? "") || 0));
  return [...view.rooms].sort((a,b) => Number(!!lit(hass,b)) - Number(!!lit(hass,a)) || recent(b) - recent(a));
}

export function directory(hass: HomeAssistant, view: Directory, rooms: Room[], open: (ids: string[], title: string) => void) {
  const all = rooms.flatMap(room => room.ids);
  const title = t(hass.locale.language, "house");
  return html`<button class="house" @click=${() => open(all,title)}>${title} · ${all.length}</button>
    <div class="rooms">${rooms.map(room => {
      const n = room.ids.filter(id => {
        const s = hass.states[id];
        return view.section === "light" ? s?.state === "on" : view.section === "cover" ? s?.state === "open" : ["heating", "cooling"].includes(String(s?.attributes.hvac_action));
      }).length;
      const path = `dusk/room${room.art}.svg${view.section === "light" && n ? "#on" : ""}`;
      const image = new URL(path, import.meta.url);
      return html`<button @click=${() => open(room.ids, room.name)}><img alt="" src=${image.href}><span>${room.name}</span>${n ? html`<b>${view.section === "light" ? n : t(hass.locale.language, view.section === "cover" ? "open_count" : "on")}</b>` : ""}</button>`;
    })}</div>`;
}
