import { expect, it, vi } from "vitest";
import { active, discover, metricsText } from "../src/cards/activities";
import { WallViewHome } from "../src/cards/home";
import { fakeHass } from "./fake-hass";

const home = () => fakeHass({
  areas: [],
  devices: [{id:"d"}, {id:"hidden",area:"garage"}],
  entities: [
    {id:"vacuum.bot", state:"cleaning", name:"Bot", attributes:{supported_features:20}},
    {id:"sensor.dishwasher_operation_state", device:"d", state:"run"},
    {id:"sensor.program_progress", device:"d", state:"45"},
    {id:"sensor.program_finish_time", device:"d", state:"2026-03-01T10:30:00Z"},
    {id:"binary_sensor.washing_machine_running", state:"on"},
    {id:"binary_sensor.washer_door", state:"on"},
    {id:"sensor.washer_power", state:"100"},
    {id:"vacuum.other", state:"cleaning", device:"hidden"},
    {id:"vacuum.hidden", state:"cleaning", hidden:true},
    {id:"sensor.custom",state:"cycle_1"},
    {id:"sensor.left",state:"180",attributes:{unit_of_measurement:"s"}},
    {id:"sensor.temperature",state:"21"},
    {id:"light.room",state:"on"},
    {id:"scene.evening"},
  ],
});

it("uses running signals and same-device metrics, without hidden or unrelated entities", () => {
  const h = home();
  const jobs = discover(h, [], ["garage"]);
  expect(jobs.map(a => a.kind)).toEqual(["vacuum","dishwasher","washer"]);
  expect(jobs.every(a => active(a,h.states[a.entity]))).toBe(true);
  vi.spyOn(Date,"now").mockReturnValue(Date.parse("2026-03-01T10:00:00Z"));
  try {
    expect(metricsText(h,jobs[1])).toBe("45% · 30 min");
    expect(metricsText(h,jobs[2])).toBe("");
  } finally {
    vi.restoreAllMocks();
  }
});

it("allows a custom cycle and excludes idle or unavailable data", () => {
  const h = home();
  const [a] = discover(h,[{kind:"washer",entity:"sensor.custom",active_states:["cycle_1"],remaining:"sensor.left"}]);
  expect(active(a,h.states[a.entity])).toBe(true);
  expect(metricsText(h,a)).toBe("3 min");
  h.states["sensor.left"].state = "unavailable";
  expect(metricsText(h,a)).toBe("");
  for (const state of ["idle","unavailable","unknown","off"]) expect(active(a,{...h.states[a.entity],state})).toBe(false);
});

customElements.define("test-activity-home",WallViewHome);
it("pages through jobs and rechecks vacuum capabilities and connection at tap time", async () => {
  const h = home();
  const call = vi.spyOn(h,"callService");
  const card = new WallViewHome();
  card.setConfig({type:"custom:wallview-home", hiddenAreas:["garage"], scenes:["scene.evening"], temperature:"sensor.temperature"});
  card.hass = h;
  document.body.append(card);
  const get = (selector: string) => card.shadowRoot!.querySelector<HTMLButtonElement>(selector);
  const click = async (selector: string) => {
    get(selector)!.click();
    await card.updateComplete;
  };
  try {
    await card.updateComplete;
    expect(card.shadowRoot!.querySelectorAll(".job")).toHaveLength(2);
    expect(get(".scene")).toBeTruthy();
    expect(get(".more")?.textContent).toBe("3");
    expect(get('[data-press="off"]')).toBeTruthy();
    await click('[aria-label="More"]');
    expect(get(".job")?.textContent).toContain("Washer");
    await click('[aria-label="More"]');
    expect(get(".v")).toBeTruthy();
    await click('[aria-label="More"]');
    await click(".job");
    h.states["vacuum.bot"].attributes.supported_features = 16;
    get('[aria-label="Pause"]')!.click();
    h.connected = false;
    get('[aria-label="Dock"]')!.click();
    expect(call).not.toHaveBeenCalled();
    h.connected = true;
    await click('[aria-label="Dock"]');
    expect(call).toHaveBeenCalledWith("vacuum","return_to_base",{},{entity_id:"vacuum.bot"});
    expect(get('[aria-label="Pause"]')).toBeNull();
    h.states["vacuum.bot"].attributes.supported_features = 4;
    card.refresh();
    await card.updateComplete;
    await click('[aria-label="Pause"]');
    expect(call).toHaveBeenCalledWith("vacuum","pause",{},{entity_id:"vacuum.bot"});
    for (const s of Object.values(h.states)) s.state = "off";
    card.refresh();
    await card.updateComplete;
    expect(get(".busy")).toBeNull();
    expect(get(".v")).toBeTruthy();
  } finally {
    card.remove();
  }
});

it("tracks managed updates, restores the first page and gives offline status priority", async () => {
  vi.useFakeTimers();
  const h = home();
  const card = new WallViewHome();
  card.managed = true;
  card.setConfig({type:"custom:wallview-home", hiddenAreas:["garage"], shortcuts:["light"]});
  card.hass = h;
  document.body.append(card);
  card.setActive(true);
  try {
    await card.updateComplete;
    const root = card.shadowRoot!;
    expect(root.querySelector(".shortcuts")).toBeTruthy();
    root.querySelector<HTMLButtonElement>('[aria-label="More"]')!.click();
    await card.updateComplete;
    const id = "binary_sensor.washing_machine_running";
    card.latest = {...h,states:{...h.states,[id]:{...h.states[id],state:"off"}}};
    await vi.advanceTimersByTimeAsync(500);
    await card.updateComplete;
    expect(root.querySelectorAll(".job")).toHaveLength(2);
    expect(root.querySelector('[aria-label="More"]')).toBeNull();
    card.offline = true;
    await card.updateComplete;
    expect(root.querySelector(".busy")).toBeNull();
    expect(root.querySelector(".slot .warn")).toBeTruthy();
  } finally {
    card.remove();
    vi.useRealTimers();
  }
});

it.each([["ms","90000","2 min"],["hours","1.5","90 min"],["d","1","1440 min"],["kWh","12",""]])("converts remaining time measured in %s", (unit, state, expected) => {
  const h = home();
  const remaining = "sensor.left";
  h.states[remaining].state = state;
  h.states[remaining].attributes.unit_of_measurement = unit;
  expect(metricsText(h, {kind:"vacuum", entity:"vacuum.bot", remaining})).toBe(expected);
});

it.each(["paused","returning"])("shows %s instead of stale estimates and skips an empty weather page", async state => {
  const h = fakeHass({areas:[], entities:[
    {id:"vacuum.bot", state, attributes:{progress:32, remaining_time:18}},
    {id:"weather.home", state:"sunny"},
  ]});
  const card = new WallViewHome();
  card.setConfig({type:"custom:wallview-home", weather:"weather.home"});
  card.hass = h;
  document.body.append(card);
  try {
    await card.updateComplete;
    const root = card.shadowRoot!;
    expect(root.querySelector(".job small")?.textContent?.toLowerCase()).toBe(state);
    expect(root.querySelector(".more")).toBeNull();
    expect(root.querySelector(".progress")).toBeNull();
  } finally {
    card.remove();
  }
});

it("keeps Rooms and the selected fifth mode visible without a bell", async () => {
  const h = fakeHass({areas:[], entities:[
    {id:"input_select.mode", state:"E", attributes:{options:["A","B","C","D","E"]}},
  ]});
  const card = new WallViewHome();
  card.managed = true;
  card.setConfig({type:"custom:wallview-home", mode:"input_select.mode"});
  card.hass = h;
  document.body.append(card);
  try {
    await card.updateComplete;
    const root = card.shadowRoot!;
    expect(root.querySelector(".actions [aria-label=Rooms]")).toBeTruthy();
    expect(root.querySelectorAll(".scenes .scene")).toHaveLength(4);
    expect(root.querySelector(".scene.current")?.textContent).toBe("E");
  } finally {
    card.remove();
  }
});

it("marks only the requested command pending while blocking competing commands", async () => {
  const h = home();
  vi.spyOn(h,"callService").mockImplementation(() => new Promise(() => {}));
  const card = new WallViewHome();
  card.setConfig({type:"custom:wallview-home"});
  card.hass = h;
  document.body.append(card);
  try {
    await card.updateComplete;
    const get = (selector: string) => card.shadowRoot!.querySelector<HTMLButtonElement>(selector)!;
    get(".job").click();
    await card.updateComplete;
    get('[aria-label="Dock"]').click();
    await card.updateComplete;
    expect(get('[aria-label="Dock"]').getAttribute("aria-busy")).toBe("true");
    expect(get('[aria-label="Pause"]').getAttribute("aria-busy")).toBe("false");
    expect(get('[aria-label="Pause"]').disabled).toBe(true);
  } finally {
    card.remove();
  }
});

it("docks directly alongside a dishwasher and ignores canceled, duplicate and offline presses", async () => {
  const h = home();
  const call = vi.spyOn(h,"callService").mockImplementation(() => new Promise(() => {}));
  const card = new WallViewHome();
  card.setConfig({type:"custom:wallview-home"});
  card.hass = h;
  document.body.append(card);
  try {
    await card.updateComplete;
    const root = card.shadowRoot!;
    const dock = root.querySelector<HTMLButtonElement>('.summary [aria-label="Dock · Bot"]')!;
    expect(root.querySelectorAll(".summary [data-press]")).toHaveLength(1);
    expect(root.querySelector(".summary + .summary")?.textContent).toContain("Dishwasher");
    expect(dock.previousElementSibling?.matches(".job")).toBe(true);
    const touch = (type: string, clientX = 0) => dock.dispatchEvent(new PointerEvent(type, {
      bubbles:true, composed:true, pointerId:1, isPrimary:true, clientX,
    }));
    for (const type of ["pointercancel","pointermove"]) {
      touch("pointerdown");
      touch(type, 20);
      touch("pointerup");
      dock.dispatchEvent(new MouseEvent("click",{detail:1}));
    }
    card.offline = true;
    dock.click();
    card.offline = false;
    h.connected = false;
    dock.click();
    h.connected = true;
    h.states["vacuum.bot"].attributes.supported_features = 4;
    dock.click();
    h.states["vacuum.bot"].attributes.supported_features = 20;
    expect(call).not.toHaveBeenCalled();
    touch("pointerdown");
    touch("pointerup");
    dock.dispatchEvent(new MouseEvent("click",{detail:1}));
    dock.click();
    expect(call).toHaveBeenCalledExactlyOnceWith("vacuum","return_to_base",{},{entity_id:"vacuum.bot"});
    await card.updateComplete;
    expect(dock.disabled).toBe(true);
    expect(dock.getAttribute("aria-busy")).toBe("true");
    expect(root.querySelector(".name")).toBeNull();
  } finally {
    card.remove();
  }
});

it("keeps a held dock press bound to its original vacuum across pages", async () => {
  const h = fakeHass({areas:[],language:"cs-CZ",entities:["One","Two","Three","Four"].map((name,i) => ({
    id:"vacuum."+i, name, state:i === 1 ? "paused" : "cleaning", attributes:{supported_features:i === 3 ? 4 : 16},
  }))});
  const call = vi.spyOn(h,"callService");
  const card = new WallViewHome();
  card.setConfig({type:"custom:wallview-home"});
  card.hass = h;
  document.body.append(card);
  try {
    await card.updateComplete;
    const root = card.shadowRoot!;
    const docks = () => root.querySelectorAll<HTMLButtonElement>('.summary [data-press="vacuum"]');
    const [first, second] = docks();
    expect(second.getAttribute("aria-label")).toBe("Do stanice · Two");
    second.click();
    expect(call).toHaveBeenCalledExactlyOnceWith("vacuum","return_to_base",{},{entity_id:"vacuum.1"});
    call.mockClear();
    const pointer = {bubbles:true, composed:true, pointerId:1, isPrimary:true};
    first.dispatchEvent(new PointerEvent("pointerdown",pointer));
    root.querySelector<HTMLButtonElement>(".more")!.click();
    first.click();
    await card.updateComplete;
    expect(docks()).toHaveLength(1);
    const third = docks()[0];
    third.dispatchEvent(new PointerEvent("pointerup",pointer));
    third.dispatchEvent(new MouseEvent("click",{detail:1}));
    first.click();
    expect(call).not.toHaveBeenCalled();
    third.click();
    expect(call).toHaveBeenCalledExactlyOnceWith("vacuum","return_to_base",{},{entity_id:"vacuum.2"});
    await card.updateComplete;
    call.mockClear();
    card.remove();
    third.click();
    expect(call).not.toHaveBeenCalled();
  } finally {
    card.remove();
  }
});

function laundry(language = "en") {
  const sensors = [
    ["a","washer_machine_state","run"], ["b","dryer_machine_state","run"],
    ["b","completion_time","2026-03-01T10:42:00Z"], ["a","washer_progress","17"],
    ["a","completion_time","2026-03-01T10:11:00Z"], ["b","dryer_progress","80"],
    ["a","washer_job_state","wash"], ["b","dryer_job_state","drying"],
  ];
  const h = fakeHass({areas:[],language,devices:[{id:"a"},{id:"b",area:"utility"}],
    entities:sensors.map(([device,,state],i) => ({id:"sensor.channel_"+i, device, state}))});
  sensors.forEach(([,translation_key],i) => {
    Object.assign(h.entities["sensor.channel_"+i], {platform:"smartthings", translation_key});
  });
  return h;
}

it("pairs simultaneous SmartThings jobs with their own phases, percentages and completion estimates", () => {
  const h = laundry();
  const jobs = discover(h);
  expect(jobs.map(a => [a.kind,a.phase])).toEqual([["washer","sensor.channel_6"],["dryer","sensor.channel_7"]]);
  vi.spyOn(Date,"now").mockReturnValue(Date.parse("2026-03-01T10:00:00Z"));
  try {
    expect(jobs.map(a => metricsText(h,a))).toEqual(["17% · 11 min","80% · 42 min"]);
    h.states["sensor.channel_5"].attributes.unit_of_measurement = "s";
    expect(metricsText(h,jobs[1])).toBe("42 min");
    h.states["sensor.channel_3"].state = "101";
    h.states["sensor.channel_4"].state = "2026-03-01T09:00:00Z";
    expect(metricsText(h,jobs[0])).toBe("");
    for (const a of jobs) {
      const s = h.states[a.entity];
      expect(active(a,s)).toBe(true);
      s.state = "pause";
      expect(active(a,s)).toBe(true);
      expect(metricsText(h,a)).toBe("");
      for (const state of ["stop","idle","none","finished","unknown","unavailable","on","drying"]) {
        expect(active(a,{...s,state})).toBe(false);
      }
    }
  } finally {
    vi.restoreAllMocks();
  }
});

it("respects mappings, visibility and ambiguous devices without inferring jobs from telemetry", () => {
  const h = laundry();
  expect(discover(h,[],["utility"]).map(a => a.kind)).toEqual(["washer"]);
  h.entities["sensor.channel_7"].hidden = true;
  const mapped = discover(h,[{kind:"dryer",entity:"sensor.channel_1",progress:"sensor.custom",name:"Cycle"}]);
  expect(mapped.map(a => a.kind)).toEqual(["dryer","washer"]);
  expect(mapped[0].progress).toBe("sensor.custom");
  expect(mapped[0].phase).toBeUndefined();
  h.entities["sensor.channel_0"].entity_category = "diagnostic";
  h.entities["sensor.channel_1"].platform = "other";
  expect(discover(h)).toEqual([]);
  const mixed = laundry();
  for (const e of Object.values(mixed.entities)) e.device_id = "a";
  expect(discover(mixed)).toEqual([]);
});

it("keeps a legacy washer signal from duplicating or reviving a SmartThings cycle", () => {
  const h = laundry();
  const id = "binary_sensor.washer_running";
  h.entities[id] = {entity_id:id,device_id:"b"};
  h.states[id] = {...h.states["sensor.channel_1"],entity_id:id,state:"on"};
  h.states["sensor.channel_1"].state = "stop";
  const jobs = discover(h);
  expect(jobs.map(a => a.kind)).toEqual(["washer","dryer"]);
  expect(jobs.filter(a => active(a,h.states[a.entity])).map(a => a.kind)).toEqual(["washer"]);
  h.entities["sensor.channel_1"].hidden = true;
  expect(discover(h).map(a => a.kind)).toEqual(["washer"]);
});

it.each([["en","Dryer","Paused"],["cs","Sušička","Pozastaveno"],["fr","Sèche-linge","En pause"]])("updates running, paused and stopped laundry in %s", async (language,label,paused) => {
  vi.useFakeTimers();
  const h = laundry(language);
  h.formatEntityState = s => "Stage " + s.state;
  const card = new WallViewHome();
  card.managed = true;
  card.setConfig({type:"custom:wallview-home"});
  card.hass = h;
  document.body.append(card);
  card.setActive(true);
  const update = async (id: string, state: string) => {
    h.states = {...h.states,[id]:{...h.states[id],state}};
    card.latest = {...h};
    await vi.advanceTimersByTimeAsync(500);
    await card.updateComplete;
  };
  try {
    await card.updateComplete;
    const jobs = () => card.shadowRoot!.querySelectorAll<HTMLButtonElement>(".job");
    expect(jobs()).toHaveLength(2);
    expect(jobs()[1].textContent).toContain(label);
    jobs()[1].click();
    await card.updateComplete;
    expect(jobs()[0].textContent).toContain("Stage drying");
    await update("sensor.channel_7","cooling");
    expect(jobs()[0].textContent).toContain("Stage cooling");
    await update("sensor.channel_1","pause");
    expect(jobs()[0].textContent).toContain(paused);
    expect(jobs()[0].querySelector(".progress")).toBeNull();
    await update("sensor.channel_1","stop");
    expect(jobs()).toHaveLength(1);
    await update("sensor.channel_0","unavailable");
    expect(jobs()).toHaveLength(0);
  } finally {
    card.remove();
    vi.useRealTimers();
  }
});
