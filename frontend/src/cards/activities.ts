import { domainOf, type HassEntity, type HomeAssistant } from "../hass";

export interface Activity {
  kind: "vacuum" | "dishwasher" | "washer" | "dryer";
  entity: string;
  name?: string;
  active_states?: string[];
  phase?: string;
  progress?: string;
  remaining?: string;
}

export function discover(h: HomeAssistant, configured: Activity[] = [], hidden: string[] = []) {
  const visible = (id: string) => {
    const e = h.entities[id];
    const d = h.devices[e?.device_id ?? ""];
    return !e?.hidden && !hidden.includes(e?.area_id ?? d?.area_id ?? "") && d?.manufacturer !== "WallView";
  };
  const result = (Array.isArray(configured) ? configured : []).filter(a =>
    typeof a?.entity === "string" && ["vacuum","dishwasher","washer","dryer"].includes(a.kind) && visible(a.entity)
  ).map(a => ({...a}));
  const device = (id: string) => h.entities[id]?.device_id;
  const mapped = new Set(result.map(a => device(a.entity)).filter(Boolean));
  const metrics = new Map<string, Partial<Activity>>();
  const laundry = new Map<string, Partial<Activity> | null>();
  for (const id in h.entities) {
    const e = h.entities[id];
    const key = e.device_id;
    if (e.platform !== "smartthings" || !key || e.entity_category || !id.startsWith("sensor.") || !visible(id)) continue;
    const token = (e as {translation_key?: string}).translation_key;
    const match = /^(washer|dryer)_(machine_state|job_state|progress)$/.exec(token ?? "");
    const item = laundry.get(key);
    if (item === null) continue;
    if (token === "completion_time") laundry.set(key, {...item, remaining:id});
    if (match) {
      const kind = match[1] as Activity["kind"];
      const field = match[2] === "machine_state" ? "entity" : match[2] === "job_state" ? "phase" : "progress";
      laundry.set(key, item?.kind && item.kind !== kind ? null : {...item, kind, [field]:id});
    }
  }
  for (const [key, a] of laundry) {
    if (a && !a.kind) metrics.set(key, a);
    else {
      if (a?.kind && a.entity && !mapped.has(key)) result.push({kind:a.kind, entity:a.entity, active_states:["run","running","pause","paused"]});
      mapped.add(key);
    }
  }
  for (const id of Object.keys(h.entities)) {
    const domain = domainOf(id);
    if (!["vacuum","sensor","binary_sensor"].includes(domain) || !visible(id)) continue;
    const key = device(id);
    if (domain === "sensor" && key) {
      const field = /[._](?:program_|cycle_)?progress$/.test(id) ? "progress" : /[._](remaining_time|time_remaining|program_finish_time|completion_time|end_time)$/.test(id) ? "remaining" : undefined;
      if (field) {
        metrics.set(key, {...metrics.get(key), [field]: id});
        continue;
      }
    }
    if (h.entities[id].entity_category || (key && mapped.has(key)) || result.some(a => a.entity === id)) continue;
    if (domain === "vacuum") result.push({kind:"vacuum", entity:id});
    else {
      const cls = h.states[id]?.attributes.device_class;
      if (domain === "binary_sensor" ? cls !== "running" && !/[._]running$/.test(id) : !/[._](operation_state|machine_state|job_state|status|state)$/.test(id)) continue;
      const label = (id + "_" + (h.devices[key ?? ""]?.name ?? "")).toLowerCase().replace(/[ .-]/g,"_");
      const kind = /(^|_)dish_?washer(_|$)/.test(label) ? "dishwasher" : /(^|_)(washer|washing_machine)(_|$)/.test(label) ? "washer" : undefined;
      if (!kind) continue;
      const previous = key && result.find(a => a.kind === kind && device(a.entity) === key);
      if (!previous) result.push({kind,entity:id});
      else if (domain === "binary_sensor" || (domainOf(previous.entity) === "sensor" && /_(operation|machine)_state$/.test(id))) previous.entity = id;
    }
  }
  return result.map(a => {
    const key = device(a.entity) ?? "";
    const data = laundry.get(key);
    const item = {...(data?.kind === a.kind ? data : data !== null && metrics.get(key)), ...a};
    if (item.phase && !visible(item.phase)) delete item.phase;
    if (item.progress && !visible(item.progress)) delete item.progress;
    if (item.remaining && !visible(item.remaining)) delete item.remaining;
    return item;
  });
}

export function active(a: Activity, s?: HassEntity) {
  if (!s || ["unknown","unavailable",""].includes(s.state)) return false;
  if (a.kind === "vacuum") return domainOf(a.entity) === "vacuum" && ["cleaning","paused","returning"].includes(s.state);
  if (Array.isArray(a.active_states)) return a.active_states.includes(s.state);
  return /^(on|run|running|washing|rinsing|spinning|drying|wash|rinse|spin|dry|in_progress|paused|pause)$/i.test(s.state);
}

export function vacuumActions(s?: HassEntity) {
  const bits = Number(s?.attributes.supported_features);
  return {
    pause: !!(bits & 4) && s?.state === "cleaning",
    return_to_base: !!(bits & 16) && (s?.state === "cleaning" || s?.state === "paused"),
  };
}

const minutesPerUnit: Record<string, number> = {
  "µs": 1 / 60000000, ms: 1 / 60000, s: 1 / 60, sec: 1 / 60, second: 1 / 60, seconds: 1 / 60,
  min: 1, minute: 1, minutes: 1, h: 60, hr: 60, hour: 60, hours: 60, d: 1440, day: 1440, days: 1440, wk: 10080,
};

export function activityMetrics(h: HomeAssistant, a: Activity, compact = false) {
  const entity = h.states[a.entity];
  if (!entity || /^(pause|paused|returning)$/i.test(entity.state)) return { text: "" };
  const p = h.states[a.progress ?? ""];
  const r = h.states[a.remaining ?? ""];
  const attrs = entity.attributes;
  const percent = Number(p ? p.state.trim() || NaN : attrs.progress ?? NaN);
  const unit = String(r ? r.attributes.unit_of_measurement ?? "min" : attrs.remaining_time_unit ?? "min").trim().toLowerCase();
  const minutes = r?.attributes.device_class === "timestamp" || r?.state.includes("T")
    ? (Date.parse(r.state) - Date.now()) / 60000
    : Number(r ? r.state.trim() || NaN : attrs.remaining_time ?? NaN) * minutesPerUnit[unit];
  const progress = (!p?.attributes.unit_of_measurement || p.attributes.unit_of_measurement === "%") && percent >= 0 && percent <= 100 ? Math.round(percent) : undefined;
  const remaining = Number.isFinite(minutes) && minutes >= 0 ? Math.ceil(minutes) : undefined;
  const values = [];
  if (progress !== undefined && (remaining === undefined || (!compact && remaining < 1000))) values.push(progress + "%");
  if (remaining !== undefined) values.push(remaining + " min");
  return { progress, text: values.join(" · ") };
}

export function metricsText(h: HomeAssistant, a: Activity) {
  return activityMetrics(h, a).text;
}
