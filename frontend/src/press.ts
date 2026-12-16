import type { HomeAssistant } from "./hass";
import { areaOf } from "./scope";
import { visible } from "./visibility";

export const PRESS_DELAY_MS = 60;
export const PRESS_HOLD_MS = 80;
export const LONG_PRESS_MS = 600;
export const SLOP_DP = 10;
export const SCENE_HOLD_MS = 1000;

export interface PressHandlers {
  tap(target: HTMLElement): void;
  longPress?(target: HTMLElement): void;
  pressed(target: HTMLElement, on: boolean): void;
}

interface PressHost extends HTMLElement {
  pressKey?(target: HTMLElement): string | false;
  sceneSource?: () => HomeAssistant | undefined;
  hass?: HomeAssistant;
  latest?: HomeAssistant;
  released?(id: string): void;
}

export function source(host: PressHost): HomeAssistant | undefined {
  return host.sceneSource ? host.sceneSource() : host.latest ?? host.hass;
}

export function sceneKey(host: PressHost, target: HTMLElement, id: string, held: boolean, config: { visibility?: unknown; hiddenAreas?: string[]; room?: string }): string | false {
  const hass = source(host);
  const state = hass?.states[id];
  if (!hass?.connected || document.hidden || !state || state.entity_id !== id || state.state === "unavailable" ||
    target.dataset.scene !== id || target.dataset.state !== state.state || target.dataset.hold !== (held ? id : undefined) ||
    (config.visibility && !visible(hass, config.visibility))) return false;
  const entry = hass.entities[id];
  const device = entry?.device_id;
  const area = areaOf(hass, id);
  if ((entry && (entry.entity_id !== id || entry.hidden || entry.entity_category)) ||
    (device && (!hass.devices[device] || hass.devices[device].manufacturer === "WallView")) ||
    (area && (hass.areas[area]?.area_id !== area || config.hiddenAreas?.includes(area))) ||
    (config.room && config.room !== area)) return false;
  return [id, held, state.state, !!entry, device, area].join("|");
}

let current: PressController | undefined;
const rejected = new WeakSet<Event>();

function listen(node: EventTarget, on: boolean, handlers: Record<string, (e: PointerEvent) => void>, capture = false): void {
  for (const [type, handler] of Object.entries(handlers)) node[on ? "addEventListener" : "removeEventListener"](type, handler as EventListener, capture);
}

export function verifyPress(scope: Node, cancel = false): void {
  if (current && scope.contains(current.host)) current.verify(cancel);
}

export class PressController {
  #target?: HTMLElement;
  #pointerId = -1;
  private x = 0;
  private y = 0;
  #long = false;
  #holding = false;
  #key?: string | false;
  #action?: string;
  #connection?: HomeAssistant["connection"];
  #pressTimer = 0;
  #longTimer = 0;

  constructor(readonly host: PressHost, private readonly handlers: PressHandlers, private readonly selector = "[data-press]") {}

  #events(on: boolean): void {
    listen(this.host, on, { pointerdown: this.#down, pointermove: this.#move, pointerup: this.up, pointercancel: this.#cancel, contextmenu: this.#contextMenu });
  }

  attach(): void {
    this.#events(true);
  }

  detach(): void {
    this.#events(false);
    this.#reset();
  }

  verify(cancel: boolean): void {
    if (cancel || !this.#target || !this.#valid(this.#target)) this.#reset();
  }

  #contextMenu = (event: Event): void => event.preventDefault();

  #down = (event: PointerEvent): void => {
    if (!event.isPrimary || rejected.has(event)) return;
    const target = event.composedPath().find(node => node instanceof HTMLElement && node.matches(this.selector)) as HTMLElement | undefined;
    if (!target || target.hasAttribute("disabled")) return;
    this.#reset();
    const scene = target.dataset.scene;
    if (scene && event.button > 0) return;
    this.#key = this.host.pressKey?.(target);
    if (this.#key === false) return;
    this.#target = target;
    this.#action = target.dataset.press;
    this.#pointerId = event.pointerId;
    this.x = event.clientX;
    this.y = event.clientY;
    this.#long = false;
    if (scene) {
      current = this;
      this.#connection = source(this.host)?.connection;
      this.#listen(true);
      this.#holding = target.hasAttribute("data-hold");
      if (this.#holding) {
        target.setAttribute("data-holding", "");
        try { target.setPointerCapture?.(event.pointerId); } catch {}
        this.#longTimer = window.setTimeout(() => {
          const valid = this.#valid(target);
          this.#reset();
          if (valid) this.handlers.longPress?.(target);
        }, SCENE_HOLD_MS);
        return;
      }
    }
    this.#pressTimer = window.setTimeout(() => this.handlers.pressed(target, true), PRESS_DELAY_MS);
    if (this.handlers.longPress && target.hasAttribute("data-long")) {
      this.#longTimer = window.setTimeout(() => {
        this.#long = true;
        this.handlers.pressed(target, false);
        if (this.#valid(target)) this.handlers.longPress?.(target);
      }, LONG_PRESS_MS);
    }
  };

  #valid(target: HTMLElement): boolean {
    return target.dataset.press === this.#action && !target.hasAttribute("disabled") &&
      (this.#key === undefined || (target.isConnected && this.#key === this.host.pressKey?.(target))) &&
      (current !== this || this.#connection === source(this.host)?.connection);
  }

  #other = (event: PointerEvent): void => {
    rejected.add(event);
    this.#reset();
  };

  #listen(on: boolean): void {
    listen(this.host.ownerDocument, on, {
      pointerdown: this.#other, pointermove: this.#move, pointerup: this.up, pointercancel: this.#lost,
      lostpointercapture: this.#lost, visibilitychange: this.#cancel,
    }, true);
    listen(this.host, on, { pointerleave: this.#lost });
    listen(window, on, { blur: this.#cancel });
  }

  #move = (event: PointerEvent): void => {
    if (!this.#target || event.pointerId !== this.#pointerId) return;
    if (Math.hypot(event.clientX - this.x, event.clientY - this.y) > SLOP_DP) return this.#reset();
    if (this.#holding) {
      const box = this.#target.getBoundingClientRect();
      if (box.width && (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom)) this.#reset();
    }
  };

  private up = (event: PointerEvent): void => {
    if (!this.#target || event.pointerId !== this.#pointerId) return;
    const target = this.#target;
    const tap = !this.#long && this.#valid(target) && (current !== this || event.composedPath().includes(target));
    const hold = this.#holding;
    this.#reset();
    if (!tap) return;
    if (hold) return this.host.released?.(target.dataset.scene!);
    this.handlers.pressed(target, true);
    window.setTimeout(() => this.handlers.pressed(target, false), PRESS_HOLD_MS);
    this.handlers.tap(target);
  };

  #lost = (event: PointerEvent): void => {
    if (event.pointerId === this.#pointerId) this.#reset();
  };

  #cancel = (): void => this.#reset();

  #reset(): void {
    window.clearTimeout(this.#pressTimer);
    window.clearTimeout(this.#longTimer);
    if (current === this) {
      current = undefined;
      this.#connection = undefined;
      this.#listen(false);
      if (this.#holding) {
        this.#holding = false;
        this.#target?.removeAttribute("data-holding");
        try { this.#target?.releasePointerCapture?.(this.#pointerId); } catch {}
      }
    }
    if (this.#target) this.handlers.pressed(this.#target, false);
    this.#target = undefined;
    this.#pointerId = -1;
  }
}
