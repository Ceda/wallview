import type { Directory } from "./dusk";
import type { HomeAssistant } from "./hass";
import type { ViewConfig } from "./strategy";
import { visible } from "./visibility";

function addMember(scope: Map<string, string>, id: string, area: string): void {
  scope.set(id, scope.has(id) && scope.get(id) !== area ? "" : area);
}

export function directoryScope(dirs: Directory[], views: ViewConfig[] = []): Map<string, string> {
  const scope = new Map<string, string>();
  for (const dir of dirs) for (const room of dir.rooms) for (const id of room.ids) {
    addMember(scope, id, room.area);
  }
  for (const view of views) if (view.area) for (const { entity } of view.cards) {
    if (typeof entity === "string" && entity.startsWith("lock.")) addMember(scope, entity, view.area);
  }
  return scope;
}

export function areaOf(hass: HomeAssistant, id: string): string | undefined {
  const entry = hass.entities[id];
  return entry?.area_id ?? (entry?.device_id ? hass.devices[entry.device_id]?.area_id ?? undefined : undefined);
}

export function inScope(hass: HomeAssistant, id: string, scope?: string | ReadonlyMap<string, string>): boolean {
  const entry = hass.entities[id];
  const state = hass.states[id];
  if (!entry || entry.entity_id !== id || entry.hidden || entry.entity_category || !state || state.entity_id !== id) return false;
  if (entry.device_id) {
    const device = hass.devices[entry.device_id];
    if (!device || device.manufacturer === "WallView") return false;
  }
  if (state.attributes.entity_id != null || entry.platform === "group") return false;
  if (scope == null) return true;
  const area = typeof scope === "string" ? scope : scope.get(id);
  return !!area && hass.areas[area]?.area_id === area && areaOf(hass, id) === area;
}

const individualCards = new Set(["custom:wallview-tile", "custom:wallview-dimmer", "custom:wallview-cover", "custom:wallview-lock"]);

export interface DisplayedScope {
  conditional: boolean;
  allows(hass: HomeAssistant, id: string): boolean;
}

export function displayedScope(views: ViewConfig[]): DisplayedScope {
  const scope = new Map<string, string>();
  const rules = new Map<string, unknown[]>();
  let conditional = false;
  for (const view of views) {
    if (view.type !== "custom:wallview-view" || !view.area) continue;
    for (const card of view.cards) {
      const ids = individualCards.has(card.type) ? [card.entity]
        : card.type === "custom:wallview-group" && Array.isArray(card.entities) ? card.entities : [];
      for (const id of ids) {
        if (typeof id !== "string") continue;
        addMember(scope, id, view.area);
        if (!rules.has(id)) rules.set(id, []);
        rules.get(id)!.push(card.visibility);
        if (card.visibility) conditional = true;
      }
    }
  }
  return {
    conditional,
    allows: (hass, id) => inScope(hass, id, scope) && rules.get(id)!.some(rule => !rule || visible(hass, rule)),
  };
}
