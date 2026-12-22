import { afterEach, describe, expect, it, vi } from "vitest";
import "../src/index";
import "../src/panel";
import "../src/details/index";
import { doorbell, Intercom, rang } from "../src/intercom";
import type { HomeAssistant } from "../src/hass";
import { fakeHass } from "./fake-hass";

const config = { camera: "camera.entry", ring: "binary_sensor.bell", lock: "lock.entry" };
const strategy = { type: "custom:wallview", doorbell: config, allow_locks: true };
const bell = doorbell(strategy)!;
const home = () => fakeHass({
  areas: [["hall", "Hall"]],
  entities: [
    { id: config.camera, state: "idle" }, { id: config.ring },
    { id: config.lock, state: "locked", area: "hall" }, { id: "event.bell", state: "unknown" },
  ],
});

class Camera extends HTMLElement {
  muted = false;
  microphoneTrack = { stop: vi.fn() };
  toggleMicrophone = vi.fn(async () => {});
  videoElement = Object.assign(new EventTarget(), {
    muted: true, play: vi.fn(async () => {}), isConnected: true, paused: false, ended: false,
    readyState: 3, playbackRate: 1,
    getVideoPlaybackQuality: () => ({ totalVideoFrames: Math.floor(performance.now() / 40), droppedVideoFrames: 0 }),
  });
  play() {
    this.report("camera-stream-status-changed", { type: "web_rtc", connecting: false, hasAudio: true });
  }
  report(name: string, detail: unknown) {
    this.dispatchEvent(new CustomEvent(name, { detail }));
  }
}
customElements.define("ha-camera-stream", Camera);

let call: Intercom | undefined;
const pointer = (button: Element, type: string, x = 0, y = 0, primary = true) =>
  button.dispatchEvent(new PointerEvent("pointer" + type, { isPrimary: primary, pointerId: 1, bubbles: true, composed: true, clientX: x, clientY: y }));

function open(playing = true, configBell = bell) {
  vi.useFakeTimers();
  const hass = home();
  hass.callService = vi.fn(async () => undefined);
  const c = call = new Intercom(configBell, hass, () => c.destroy());
  document.body.append(c.dialog);
  c.dialog.showModal();
  c.update(hass, true);
  const button = (id: string) => c.dialog.querySelector<HTMLButtonElement>("#" + id)!;
  const camera = c.dialog.querySelector("ha-camera-stream") as Camera;
  if (playing) camera.play();
  return { c, hass, camera, unlock: button("unlock"), talk: button("talk"), listen: button("listen") };
}

function audioPlatform(kinds = ["audioinput", "audiooutput"], state = "granted") {
  const permission = Object.assign(new EventTarget(), { state });
  const devices = Object.assign(new EventTarget(), {
    getUserMedia: vi.fn(),
    enumerateDevices: vi.fn(async () => kinds.map(kind => ({ kind }))),
  });
  vi.stubGlobal("navigator", { mediaDevices: devices, permissions: { query: async () => permission } });
  vi.stubGlobal("isSecureContext", true);
  return { permission, devices };
}

async function talkReady() {
  audioPlatform();
  const result = open();
  await vi.advanceTimersByTimeAsync(700);
  result.camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
  return result;
}

async function mount(hass: HomeAssistant) {
  vi.useFakeTimers();
  const panel = document.createElement("wallview-panel-impl") as HTMLElement & { hass: HomeAssistant; panel: unknown };
  panel.panel = { config: { dashboard: "house" } };
  panel.hass = hass;
  document.body.append(panel);
  await vi.advanceTimersByTimeAsync(100);
  const root = panel.shadowRoot!;
  const manual = () => root.querySelector("wallview-home")!.dispatchEvent(new CustomEvent("wallview-doorbell", { bubbles: true, composed: true }));
  const ring = (timestamp = Date.now()) => {
    const next = { ...hass.states[config.ring], state: "on", last_changed: new Date(timestamp).toISOString() };
    panel.hass = { ...hass, states: { ...hass.states, [config.ring]: next } };
  };
  return { panel, root, manual, ring };
}

afterEach(() => {
  call?.destroy();
  call = undefined;
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("doorbell", () => {
  it("only accepts explicit entity IDs and a boolean lock permission", () => {
    expect(doorbell({})).toBeUndefined();
    expect(doorbell({ doorbell: { camera: "camera.one, camera.two" } })).toBeUndefined();
    expect(doorbell({ ...strategy, allow_locks: "true" })?.lock).toBeUndefined();
    expect(doorbell({ ...strategy, doorbell: { ...config, lock: "lock.all,lock.entry" } })?.lock).toBeUndefined();
  });

  it("requires a fresh rising edge on a continuous connection", () => {
    const old = home();
    const next = home();
    next.connection = old.connection;
    const ring = next.states[config.ring];
    ring.state = "on";
    expect(rang(bell, old, next, 0)).toBe(false);
    ring.last_changed = new Date().toISOString();
    expect(rang(bell, old, next, 0)).toBe(true);
    expect(rang(bell, next, next, 0)).toBe(false);
    expect(rang(bell, old, next, Date.now() + 1)).toBe(false);
    expect(rang(bell, { ...old, connected: false }, next, 0)).toBe(false);
    expect(rang(bell, home(), next, 0)).toBe(false);
  });

  it("filters event types and rejects restored or repeated events", () => {
    const old = home();
    const next = home();
    next.connection = old.connection;
    const d = { ...bell, ring: "event.bell", event_type: "press" };
    const event = next.states[d.ring];
    event.state = new Date().toISOString();
    expect(rang(d, old, next, 0)).toBe(false);
    event.attributes.event_type = "press";
    expect(rang(d, old, next, 0)).toBe(true);
    old.states[d.ring].state = "unavailable";
    expect(rang(d, old, next, 0)).toBe(false);
    expect(rang(d, next, next, 0)).toBe(false);
  });

  it("ignores stale touches, cancels movement and confirms only an actual unlock", () => {
    const { c, hass, unlock } = open();
    pointer(unlock, "down");
    vi.advanceTimersByTime(1100);
    expect(hass.callService).not.toHaveBeenCalled();
    pointer(unlock, "down");
    pointer(unlock, "move", 12);
    vi.advanceTimersByTime(1100);
    expect(hass.callService).not.toHaveBeenCalled();
    pointer(unlock, "down");
    vi.advanceTimersByTime(999);
    expect(hass.callService).not.toHaveBeenCalled();
    vi.advanceTimersByTime(10);
    expect(hass.callService).toHaveBeenCalledWith("lock", "unlock", {}, { entity_id: config.lock });
    expect(unlock.disabled).toBe(true);
    expect(unlock.textContent).toContain("Unlocking");
    hass.states[config.lock].state = "unlocked";
    c.update(hass, true);
    expect(unlock.textContent).toContain("Unlocked");
    expect(hass.callService).toHaveBeenCalledTimes(1);
  });

  it("fails closed on another finger, disconnect, hidden or code-protected lock", () => {
    const { c, hass, unlock } = open();
    vi.advanceTimersByTime(700);
    pointer(unlock, "down");
    pointer(unlock, "down", 0, 0, false);
    vi.advanceTimersByTime(1100);
    pointer(unlock, "down");
    c.update({ ...hass, connected: false }, true);
    vi.advanceTimersByTime(1100);
    expect(hass.callService).not.toHaveBeenCalled();
    hass.entities[config.lock].hidden = true;
    c.update(hass, true);
    vi.advanceTimersByTime(700);
    expect(unlock.disabled).toBe(true);
    hass.entities[config.lock].hidden = false;
    hass.states[config.lock].attributes.code_format = "number";
    c.update(hass, true);
    expect(unlock.disabled).toBe(true);
  });

  it("blocks group locks and cancels an in-progress hold on configuration change", () => {
    const { c, hass, unlock } = open();
    vi.advanceTimersByTime(700);
    hass.entities[config.lock].platform = "group";
    c.update(hass, true);
    expect(unlock.disabled).toBe(true);
    hass.entities[config.lock].platform = "demo";
    c.update(hass, true);
    pointer(unlock, "down");
    vi.advanceTimersByTime(800);
    c.disableUnlock();
    vi.advanceTimersByTime(400);
    expect(hass.callService).not.toHaveBeenCalled();
    expect(c.dialog.querySelector("#unlock")).toBeNull();
  });

  it("times out without confirmation and cancels holds on close", () => {
    const { c, hass, unlock } = open();
    vi.advanceTimersByTime(700);
    pointer(unlock, "down");
    vi.advanceTimersByTime(6100);
    expect(c.dialog.textContent).toContain("Not responding");
    pointer(unlock, "down");
    c.destroy();
    vi.advanceTimersByTime(1100);
    expect(hass.callService).toHaveBeenCalledTimes(1);
  });

  it.each(["on", "connecting"])("never starts capture when Stop goes from %s to off during a press", async state => {
    const { camera, talk } = await talkReady();
    camera.toggleMicrophone.mockImplementation(async () => camera.report("microphone-changed", { state }));
    pointer(talk, "down");
    pointer(talk, "up");
    expect(talk.textContent).toBe("Stop");
    pointer(talk, "down");
    camera.report("microphone-changed", { state: "off" });
    pointer(talk, "up");
    expect(camera.toggleMicrophone).toHaveBeenCalledOnce();
  });

  it.each(["stop", "close"])("ignores delayed microphone permission after %s", async action => {
    const { c, camera, talk } = await talkReady();
    let reject!: () => void;
    camera.toggleMicrophone.mockImplementationOnce(() => new Promise<void>((_, fail) => {
      reject = fail;
      camera.report("microphone-changed", { state: "connecting" });
    })).mockImplementationOnce(async () => camera.report("microphone-changed", { state: "off" }));
    pointer(talk, "down");
    pointer(talk, "up");
    pointer(talk, "down");
    if (action === "close") c.destroy();
    else {
      camera.report("microphone-changed", { state: "on" });
      pointer(talk, "up");
      expect(camera.toggleMicrophone).toHaveBeenCalledTimes(2);
    }
    reject();
    await Promise.resolve();
    expect(c.dialog.textContent).not.toContain("Audio failed");
  });

  it("requires playback throughout the hold and pins a single snapshot after failure", () => {
    const { c, hass, camera, unlock } = open(false);
    vi.advanceTimersByTime(700);
    expect(unlock.disabled).toBe(true);
    pointer(unlock, "down");
    vi.advanceTimersByTime(1100);
    camera.play();
    expect(unlock.disabled).toBe(true);
    vi.advanceTimersByTime(700);
    expect(unlock.disabled).toBe(false);
    pointer(unlock, "down");
    vi.advanceTimersByTime(900);
    const picture = "/api/camera_proxy/camera.entry?token=first";
    hass.states[config.camera].attributes.entity_picture = picture;
    camera.report("camera-stream-status-changed", { connecting: false, disconnected: "stream_failed" });
    hass.states[config.camera].attributes.entity_picture = "/api/camera_proxy/camera.entry?token=second";
    c.update(hass, true);
    expect(c.dialog.querySelector("img")?.getAttribute("src")).toBe(picture);
    expect(unlock.disabled).toBe(true);
    pointer(unlock, "down");
    vi.advanceTimersByTime(1100);
    expect(hass.callService).not.toHaveBeenCalled();
  });

  it.each(["pause", "ended", "waiting", "stalled", "seeking"])("cancels immediately on %s even if playback resumes", event => {
    const { hass, camera, unlock } = open();
    vi.advanceTimersByTime(700);
    pointer(unlock, "down");
    expect(unlock.classList.contains("holding")).toBe(true);
    vi.advanceTimersByTime(800);
    camera.videoElement.dispatchEvent(new Event(event));
    expect(unlock.disabled).toBe(true);
    vi.advanceTimersByTime(1000);
    expect(unlock.disabled).toBe(false);
    expect(hass.callService).not.toHaveBeenCalled();
  });

  it.each(["paused", "ended", "frozen", "dropped", "missing", "inaccessible"])("rejects %s media despite unchanged loaded status", async fault => {
    const { hass, camera, unlock, talk } = await talkReady();
    pointer(unlock, "down");
    vi.advanceTimersByTime(800);
    const video = camera.videoElement;
    if (fault === "paused" || fault === "ended") video[fault] = true;
    if (fault === "missing") Object.assign(camera, { videoElement: undefined });
    if (fault === "inaccessible") Object.defineProperty(camera, "videoElement", { get() { throw Error(); } });
    if (fault === "frozen" || fault === "dropped") {
      const frozen = video.getVideoPlaybackQuality().totalVideoFrames;
      video.getVideoPlaybackQuality = () => {
        const drops = fault === "dropped" ? Math.floor(performance.now() / 40) - frozen : 0;
        return { totalVideoFrames: frozen + drops, droppedVideoFrames: drops };
      };
    }
    vi.advanceTimersByTime(600);
    expect(unlock.disabled).toBe(true);
    expect(hass.callService).not.toHaveBeenCalled();
    expect(talk.disabled).toBe(false);
  });

  it("waits for new HLS frames at the deadline and cancels on video replacement", () => {
    const { camera, unlock, hass } = open();
    camera.report("camera-stream-status-changed", { type: "hls", connecting: false });
    vi.advanceTimersByTime(700);
    pointer(unlock, "down");
    vi.advanceTimersByTime(900);
    camera.videoElement = new Camera().videoElement;
    vi.advanceTimersByTime(800);
    expect(hass.callService).not.toHaveBeenCalled();
    pointer(unlock, "down");
    vi.advanceTimersByTime(900);
    const counter = camera.videoElement.getVideoPlaybackQuality;
    const frozen = counter();
    camera.videoElement.getVideoPlaybackQuality = () => frozen;
    vi.advanceTimersByTime(100);
    expect(hass.callService).not.toHaveBeenCalled();
    camera.videoElement.getVideoPlaybackQuality = counter;
    vi.advanceTimersByTime(100);
    expect(hass.callService).toHaveBeenCalledOnce();
  });

  it("keeps image streams and players without frame counters viewable but cannot unlock", () => {
    const { camera, unlock, hass } = open();
    Object.assign(camera.videoElement, { getVideoPlaybackQuality: undefined });
    vi.advanceTimersByTime(1000);
    expect(unlock.disabled).toBe(true);
    camera.report("camera-stream-status-changed", { type: "mjpeg", connecting: false });
    vi.advanceTimersByTime(13000);
    expect(camera.isConnected).toBe(true);
    expect(unlock.disabled).toBe(true);
    expect(hass.callService).not.toHaveBeenCalled();
  });

  it("cancels a hold across a stall, times out later stalls and rejects missing cameras", () => {
    const { c, hass, camera, unlock } = open();
    vi.advanceTimersByTime(700);
    pointer(unlock, "down");
    const stall = () => camera.report("camera-stream-status-changed", { type: "web_rtc", connecting: true });
    stall();
    camera.play();
    vi.advanceTimersByTime(1100);
    expect(hass.callService).not.toHaveBeenCalled();
    stall();
    vi.advanceTimersByTime(12001);
    expect(camera.isConnected).toBe(false);
    expect(unlock.disabled).toBe(true);
    delete hass.states[config.camera];
    c.update(hass, true);
    vi.advanceTimersByTime(700);
    expect(unlock.disabled).toBe(true);
  });

  it.each(["manual", "ring"])("opens a labeled WPE snapshot immediately on %s and returns Home", async source => {
    vi.stubGlobal("HTMLVideoElement", undefined);
    const hass = home();
    hass.states[config.camera].attributes.entity_picture = "/api/camera_proxy/camera.entry";
    hass.connection.sendMessagePromise = async () => ({ strategy }) as never;
    const { root, manual, ring } = await mount(hass);
    if (source === "manual") manual();
    else ring();
    const dialog = root.querySelector("dialog")!;
    expect(dialog.querySelector("ha-camera-stream")).toBeNull();
    expect(dialog.querySelector("img")?.alt).toBe("Snapshot");
    expect(dialog.querySelector("output")?.textContent).toBe("Snapshot");
    await vi.advanceTimersByTimeAsync(700);
    expect(dialog.querySelector("footer")?.hidden).toBe(true);
    expect(dialog.textContent).not.toContain("Hold 1 s");
    if (source === "manual") {
      const close = dialog.querySelector("#hangup")!;
      pointer(close, "down");
      pointer(close, "up");
    } else {
      pointer(dialog, "down", 50, 150);
      pointer(dialog, "up", 50, 80);
    }
    expect(root.querySelector("dialog")).toBeNull();
    expect(root.querySelector("wallview-home")).toBeTruthy();
  });

  it.each(["strategy", "url"])("keeps a kiosk identified by %s visual-only despite exposed APIs and two-way camera metadata", async source => {
    const { devices } = audioPlatform();
    if (source === "url") vi.stubGlobal("location", { search: "?panel=hall" });
    const { camera, talk, listen, unlock } = open(true, doorbell(source === "url" ? strategy : { ...strategy, panel: "hall" })!);
    camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
    expect(unlock.textContent).not.toContain("Hold");
    await vi.advanceTimersByTimeAsync(700);
    expect(unlock.disabled).toBe(false);
    expect(unlock.textContent).toContain("Hold 1 s");
    for (const button of [talk, listen]) {
      expect(button.hidden && button.disabled).toBe(true);
      pointer(button, "down");
      pointer(button, "up");
    }
    expect(devices.enumerateDevices).not.toHaveBeenCalled();
    expect(devices.getUserMedia).not.toHaveBeenCalled();
    expect(camera.toggleMicrophone).not.toHaveBeenCalled();
    expect(camera.muted).toBe(true);
  });

  it("rejects denied capture and missing output even with WebRTC and browser APIs", async () => {
    const { devices } = audioPlatform(["audioinput"], "denied");
    const { camera, talk, listen } = open();
    camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
    await vi.advanceTimersByTimeAsync(700);
    expect(talk.disabled && listen.disabled).toBe(true);
    expect(devices.getUserMedia).not.toHaveBeenCalled();
  });

  it("ignores a stale device list after a failed route recheck", async () => {
    const { devices } = audioPlatform();
    let resolve!: (list: { kind: string }[]) => void;
    const late = new Promise<{ kind: string }[]>(done => { resolve = done; });
    devices.enumerateDevices.mockReturnValueOnce(late).mockRejectedValueOnce(Error());
    const { camera, talk, listen } = open();
    camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
    devices.dispatchEvent(new Event("devicechange"));
    await vi.advanceTimersByTimeAsync(700);
    resolve([{ kind: "audioinput" }, { kind: "audiooutput" }]);
    await vi.advanceTimersByTimeAsync(0);
    expect(talk.disabled && listen.disabled).toBe(true);
    expect(devices.getUserMedia).not.toHaveBeenCalled();
  });

  it("allows an explicit permission prompt and keeps Stop available during device refresh", async () => {
    const { permission, devices } = audioPlatform(undefined, "prompt");
    const { camera, talk } = open();
    camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
    await vi.advanceTimersByTimeAsync(700);
    expect(devices.getUserMedia).not.toHaveBeenCalled();
    camera.toggleMicrophone.mockImplementation(async () => camera.report("microphone-changed", { state: "connecting" }));
    pointer(talk, "down");
    pointer(talk, "up");
    expect(camera.toggleMicrophone).toHaveBeenCalledOnce();
    permission.state = "granted";
    permission.dispatchEvent(new Event("change"));
    devices.dispatchEvent(new Event("devicechange"));
    camera.report("microphone-changed", { state: "on" });
    expect(talk.textContent).toBe("Stop");
    expect(talk.disabled).toBe(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(camera.microphoneTrack.stop).not.toHaveBeenCalled();
  });

  it("mutes on output loss and stops capture on permission loss", async () => {
    const { permission, devices } = audioPlatform();
    const { camera, talk, listen } = open();
    camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
    await vi.advanceTimersByTimeAsync(700);
    pointer(listen, "down");
    pointer(listen, "up");
    expect(camera.muted).toBe(false);
    devices.enumerateDevices.mockResolvedValue([]);
    devices.dispatchEvent(new Event("devicechange"));
    await vi.advanceTimersByTimeAsync(0);
    expect(camera.muted && listen.disabled && talk.disabled).toBe(true);
    devices.enumerateDevices.mockResolvedValue([{ kind: "audioinput" }]);
    devices.dispatchEvent(new Event("devicechange"));
    await vi.advanceTimersByTimeAsync(0);
    camera.report("microphone-changed", { state: "on" });
    permission.state = "denied";
    permission.dispatchEvent(new Event("change"));
    await vi.advanceTimersByTimeAsync(0);
    expect(camera.microphoneTrack.stop).toHaveBeenCalled();
    expect(talk.textContent).toBe("Stop");
    expect(talk.disabled).toBe(false);
    camera.report("microphone-changed", { state: "off" });
    expect(talk.disabled).toBe(true);
  });

  it("uses reported WebRTC capabilities and stops the track on close", async () => {
    audioPlatform();
    const { c, camera, talk, listen } = open();
    await vi.advanceTimersByTimeAsync(700);
    expect(camera.muted).toBe(true);
    camera.report("camera-capabilities-changed", { capabilities: { two_way_audio: true } });
    camera.report("camera-stream-status-changed", { type: "hls", hasAudio: true, connecting: false });
    expect(talk.disabled).toBe(true);
    pointer(listen, "down");
    pointer(listen, "up");
    expect(camera.videoElement.play).toHaveBeenCalled();
    camera.report("camera-stream-status-changed", { type: "web_rtc", hasAudio: true, connecting: false });
    expect(talk.disabled).toBe(false);
    pointer(talk, "up");
    expect(camera.toggleMicrophone).not.toHaveBeenCalled();
    pointer(talk, "down");
    pointer(talk, "up");
    expect(camera.toggleMicrophone).toHaveBeenCalledOnce();
    camera.report("microphone-changed", { state: "on" });
    expect(talk.textContent).toBe("Stop");
    c.destroy();
    expect(camera.microphoneTrack.stop).toHaveBeenCalledOnce();
    expect(camera.isConnected).toBe(false);
  });

  it("labels the still image when a stream never connects and reports image failure", () => {
    const { c, hass, camera, talk, listen } = open(false);
    hass.states[config.camera].attributes.entity_picture = "/api/camera_proxy/camera.entry";
    vi.advanceTimersByTime(12001);
    expect(camera.isConnected).toBe(false);
    expect(c.dialog.textContent).toContain("Snapshot");
    expect(talk.disabled && listen.disabled).toBe(true);
    c.dialog.querySelector("img")!.dispatchEvent(new Event("error"));
    expect(c.dialog.textContent).toContain("Camera unavailable");
  });

  it("reports denial, releases the stream on disconnect and drops stale events", () => {
    const { c, hass, camera, talk } = open();
    vi.advanceTimersByTime(700);
    camera.report("camera-stream-status-changed", { type: "web_rtc", connecting: false });
    camera.report("microphone-changed", { state: "denied" });
    expect(talk.disabled).toBe(true);
    expect(c.dialog.textContent).toContain("Audio failed");
    c.update({ ...hass, connected: false }, true);
    expect(camera.microphoneTrack.stop).toHaveBeenCalledOnce();
    camera.report("microphone-changed", { state: "on" });
    expect(talk.getAttribute("aria-pressed")).toBe("false");
    expect(c.dialog.textContent).toContain("Connecting");
  });

  it("keeps an existing call camera-only through reconnect and ignores a replaced connection's late config", async () => {
    const hass = home();
    hass.callService = vi.fn(async () => undefined);
    hass.connection.sendMessagePromise = async () => ({ strategy }) as never;
    const { panel, root, manual, ring } = await mount(hass);
    manual();
    const unlock = root.querySelector<HTMLButtonElement>("#unlock")!;
    (root.querySelector("ha-camera-stream") as Camera).play();
    vi.advanceTimersByTime(700);
    expect(unlock.disabled).toBe(false);
    pointer(unlock, "down");
    panel.hass = { ...hass, connected: false };
    let late!: () => void;
    hass.connection.sendMessagePromise = () => new Promise(resolve => { late = () => resolve({ strategy } as never); });
    panel.hass = hass;
    await vi.advanceTimersByTimeAsync(0);
    const replacement = home();
    replacement.connection.sendMessagePromise = async () => ({ strategy: { ...strategy, allow_locks: false, doorbell: { camera: config.camera } } }) as never;
    panel.hass = replacement;
    await vi.advanceTimersByTimeAsync(0);
    late();
    (root.querySelector("ha-camera-stream") as Camera).play();
    await vi.advanceTimersByTimeAsync(1200);
    expect(unlock.disabled).toBe(true);
    expect(hass.callService).not.toHaveBeenCalled();
    const close = root.querySelector("#hangup")!;
    pointer(close, "down");
    pointer(close, "up");
    manual();
    expect(root.querySelector("dialog")).toBeNull();
    await vi.advanceTimersByTimeAsync(36000);
    hass.connection = replacement.connection;
    ring();
    expect(root.querySelector("dialog")).toBeNull();
    manual();
    expect(root.querySelector("dialog")).toBeTruthy();
    expect(root.querySelector("#unlock")).toBeNull();
  });

  it("rejects split reconnect replays even with a fast source clock", async () => {
    const hass = home();
    const display = fakeHass({ areas: [], entities: [{ id: "light.screen", device: "panel", state: "off" }] });
    Object.assign(hass.states, display.states);
    Object.assign(hass.entities, display.entities);
    hass.connection.sendMessagePromise = async () => ({ strategy: { ...strategy, panel: "panel" } }) as never;
    const { panel, root, ring } = await mount(hass);
    const time = Date.now() + 1500;
    ring(time);
    expect(root.querySelector("dialog")).toBeTruthy();
    root.querySelector("dialog")!.dispatchEvent(new Event("cancel"));
    panel.hass = { ...hass, connected: false };
    panel.hass = hass;
    await vi.advanceTimersByTimeAsync(100);
    ring(time);
    expect(root.querySelector("dialog")).toBeNull();
    panel.hass = hass;
    ring(time + 1);
    expect(root.querySelector("dialog")).toBeTruthy();
  });

  it("settles cached YAML reads on reconnect and discards a concurrent stale grant", async () => {
    const hass = home();
    let notify!: (event: unknown) => void;
    const updated = () => notify({ data: { url_path: "house" } });
    const unsubscribe = vi.fn();
    hass.connection.subscribeEvents = async callback => { notify = callback; return unsubscribe; };
    const reads: unknown[] = [];
    let finish!: () => void;
    hass.connection.sendMessagePromise = message => {
      reads.push(message.force);
      if (message.force && reads.length <= 6) updated();
      if (reads.length === 4) return new Promise(resolve => { finish = () => resolve({ strategy } as never); });
      return Promise.resolve({ strategy: { ...strategy, allow_locks: reads.length < 5 } } as never);
    };
    const { panel, root, manual } = await mount(hass);
    expect(reads).toEqual([true, false]);
    expect(unsubscribe).not.toHaveBeenCalled();
    panel.hass = { ...hass, connected: false };
    panel.hass = hass;
    await vi.advanceTimersByTimeAsync(100);
    expect(reads).toEqual([true, false, true, false]);
    expect(unsubscribe).toHaveBeenCalledOnce();
    manual();
    expect(root.querySelector("dialog")).toBeNull();
    updated();
    finish();
    await vi.advanceTimersByTimeAsync(36000);
    expect(reads).toEqual([true, false, true, false, false]);
    manual();
    expect(root.querySelector("dialog")).toBeTruthy();
    expect(root.querySelector("#unlock")).toBeNull();
  });

  it("fails closed on a rejected subscription and ignores obsolete callbacks after reattachment", async () => {
    const hass = home();
    let notify!: (event: unknown) => void;
    hass.connection.subscribeEvents = async callback => { notify = callback; return () => undefined; };
    hass.connection.sendMessagePromise = async () => ({ strategy }) as never;
    const { panel, root, manual, ring } = await mount(hass);
    panel.remove();
    hass.connection.subscribeEvents = async () => { throw Error("offline"); };
    document.body.append(panel);
    await vi.advanceTimersByTimeAsync(100);
    manual();
    ring();
    expect(root.querySelector("dialog")).toBeNull();
    hass.connection.subscribeEvents = async () => () => undefined;
    await vi.advanceTimersByTimeAsync(36000);
    notify({ data: { url_path: "house" } });
    manual();
    expect(root.querySelector("#unlock")).toBeTruthy();
  });

  it("unsubscribes a late registration and drops its updates without replacing fresh permissions", async () => {
    const hass = home();
    const unsubscribe = vi.fn();
    let finish!: () => void;
    let stale!: (event: unknown) => void;
    hass.connection.subscribeEvents = callback => new Promise(resolve => {
      stale = callback;
      finish = () => resolve(unsubscribe);
    });
    hass.connection.sendMessagePromise = vi.fn(async () => ({ strategy }) as never);
    const { panel, root, manual } = await mount(hass);
    const fresh = home();
    fresh.connection.sendMessagePromise = async () => ({ strategy: { ...strategy, allow_locks: false } }) as never;
    panel.hass = fresh;
    await vi.advanceTimersByTimeAsync(100);
    finish();
    await vi.advanceTimersByTimeAsync(0);
    expect(unsubscribe).toHaveBeenCalledOnce();
    stale({ data: { url_path: "house" } });
    expect(hass.connection.sendMessagePromise).not.toHaveBeenCalled();
    manual();
    expect(root.querySelector("dialog")).toBeTruthy();
    expect(root.querySelector("#unlock")).toBeNull();
  });

  it("abandons a ring if cancellation of the previous gesture invalidates the dashboard", async () => {
    const hass = home();
    let notify!: (event: unknown) => void;
    hass.connection.subscribeEvents = async callback => { notify = callback; return () => undefined; };
    hass.connection.sendMessagePromise = async () => ({ strategy }) as never;
    const { root, ring } = await mount(hass);
    const card = root.querySelector("wallview-home")!;
    card.addEventListener("pointercancel", () => notify({ data: { url_path: "house" } }));
    pointer(card, "down");
    ring();
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("rejects string permissions for both generated room locks and the intercom", async () => {
    const hass = home();
    hass.connection.sendMessagePromise = async () => ({ strategy: { ...strategy, allow_locks: "false" } }) as never;
    const { root, manual } = await mount(hass);
    expect(root.querySelectorAll(".page")).toHaveLength(1);
    manual();
    expect(root.querySelector("dialog")).toBeTruthy();
    expect(root.querySelector("#unlock")).toBeNull();
  });

  it("cancels a Home scene hold on a ring and revokes an ongoing unlock on dashboard update", async () => {
    const hass = home();
    const scene = fakeHass({ areas: [], entities: [{ id: "scene.night" }] });
    Object.assign(hass.states, scene.states);
    Object.assign(hass.entities, scene.entities);
    let notify!: (event: unknown) => void;
    hass.connection.subscribeEvents = async callback => { notify = callback; return () => undefined; };
    hass.connection.sendMessagePromise = async () => ({ strategy: { ...strategy, hold_scenes: ["scene.night"] } }) as never;
    hass.callService = vi.fn(async () => undefined);
    const { root, ring } = await mount(hass);
    const target = root.querySelector("wallview-home")!.shadowRoot!.querySelector("[data-hold]")!;
    pointer(target, "down");
    expect(target.hasAttribute("data-holding")).toBe(true);
    ring();
    expect(target.hasAttribute("data-holding")).toBe(false);
    (root.querySelector("ha-camera-stream") as Camera).play();
    await vi.advanceTimersByTimeAsync(2000);
    const unlock = root.querySelector("#unlock")!;
    pointer(unlock, "down");
    expect(unlock.classList.contains("holding")).toBe(true);
    notify({ data: { url_path: "house" } });
    await vi.advanceTimersByTimeAsync(1100);
    expect(root.querySelector("#unlock")).toBeNull();
    expect(hass.callService).not.toHaveBeenCalled();
  });

  it("interrupts a lock hold, stops media on display off and restores the overlay", async () => {
    const hass = home();
    const display = fakeHass({ areas: [], entities: [{ id: "light.screen", device: "panel", state: "on" }] });
    Object.assign(hass.states, display.states);
    Object.assign(hass.entities, display.entities);
    hass.callService = vi.fn(async () => undefined);
    hass.connection.sendMessagePromise = async () => ({ strategy: { ...strategy, panel: "panel" } }) as never;
    const { panel, root, ring } = await mount(hass);
    panel.dispatchEvent(new CustomEvent("wallview-details", { detail: { config: { entity: config.lock } } }));
    await vi.advanceTimersByTimeAsync(100);
    const overlay = root.querySelector(".open wallview-lock-impl")!;
    const hold = overlay.shadowRoot!.querySelector("[data-hold]")!;
    pointer(hold, "down");
    expect(hold.hasAttribute("data-holding")).toBe(true);
    ring();
    expect(hold.hasAttribute("data-holding")).toBe(false);
    await vi.advanceTimersByTimeAsync(2000);
    expect(hass.callService).not.toHaveBeenCalled();
    const player = root.querySelector("ha-camera-stream") as Camera;
    panel.hass = { ...hass, states: { ...hass.states, "light.screen": { ...hass.states["light.screen"], state: "off" } } };
    expect(player.microphoneTrack.stop).toHaveBeenCalledOnce();
    expect(player.isConnected).toBe(false);
    panel.hass = hass;
    await vi.advanceTimersByTimeAsync(700);
    const close = root.querySelector("#hangup")!;
    pointer(close, "down");
    pointer(close, "up");
    expect(root.querySelector("dialog")).toBeNull();
    expect(root.querySelector(".open wallview-lock-impl")).toBe(overlay);
  });

  it("opens from normalized strategy, stays through another ring and swipes home", async () => {
    const hass = home();
    hass.connection.sendMessagePromise = async () => ({ strategy: { type: strategy.type, options: strategy } }) as never;
    const panel = document.createElement("wallview-panel-impl") as HTMLElement & { hass: HomeAssistant; panel: unknown };
    panel.panel = { config: { dashboard: "house" } };
    panel.hass = hass;
    document.body.append(panel);
    await vi.waitFor(() => expect(panel.shadowRoot!.querySelector("wallview-home")).toBeTruthy());
    const root = panel.shadowRoot!;
    const card = root.querySelector("wallview-home")!;
    card.dispatchEvent(new CustomEvent("wallview-doorbell", { bubbles: true, composed: true }));
    const first = root.querySelector("dialog")!;
    expect(first?.open).toBe(true);
    const ring = { ...hass.states[config.ring], state: "on", last_changed: new Date().toISOString() };
    panel.hass = { ...hass, states: { ...hass.states, [config.ring]: ring } };
    expect(root.querySelector("dialog")).toBe(first);
    pointer(first, "down", 50, 150);
    pointer(first, "up", 50, 80);
    expect(root.querySelector("dialog")).toBeNull();
    panel.hass = hass;
    panel.hass = { ...hass, states: { ...hass.states, [config.ring]: ring } };
    expect(root.querySelector("dialog")).toBeNull();
    panel.hass = hass;
    const fresh = { ...ring, last_changed: new Date(Date.parse(ring.last_changed) + 1).toISOString() };
    panel.hass = { ...hass, states: { ...hass.states, [config.ring]: fresh } };
    expect(root.querySelector("dialog")?.open).toBe(true);
  });
});
