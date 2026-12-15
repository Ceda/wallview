export const PRESS_DELAY_MS = 60;
export const PRESS_HOLD_MS = 80;
export const LONG_PRESS_MS = 600;
export const SLOP_DP = 10;

export interface PressHandlers {
  tap(target: HTMLElement): void;
  longPress?(target: HTMLElement): void;
  pressed(target: HTMLElement, on: boolean): void;
}

export class PressController {
  private target?: HTMLElement;
  private pointerId = -1;
  private x = 0;
  private y = 0;
  private long = false;
  private pressTimer = 0;
  private longTimer = 0;

  constructor(private readonly host: HTMLElement, private readonly handlers: PressHandlers, private readonly selector = "[data-press]") {}

  attach(): void {
    this.host.addEventListener("pointerdown", this.down);
    this.host.addEventListener("pointermove", this.move);
    this.host.addEventListener("pointerup", this.up);
    this.host.addEventListener("pointercancel", this.cancel);
    this.host.addEventListener("contextmenu", this.contextMenu);
  }

  detach(): void {
    this.host.removeEventListener("pointerdown", this.down);
    this.host.removeEventListener("pointermove", this.move);
    this.host.removeEventListener("pointerup", this.up);
    this.host.removeEventListener("pointercancel", this.cancel);
    this.host.removeEventListener("contextmenu", this.contextMenu);
    this.reset();
  }

  private contextMenu = (event: Event): void => event.preventDefault();

  private down = (event: PointerEvent): void => {
    if (!event.isPrimary) return;
    const target = (event.composedPath().find((node) => node instanceof HTMLElement && node.matches(this.selector)) as HTMLElement | undefined) ?? undefined;
    if (!target || target.hasAttribute("disabled")) return;
    this.reset();
    this.target = target;
    this.pointerId = event.pointerId;
    this.x = event.clientX;
    this.y = event.clientY;
    this.long = false;
    this.pressTimer = window.setTimeout(() => this.handlers.pressed(target, true), PRESS_DELAY_MS);
    if (this.handlers.longPress && target.hasAttribute("data-long")) {
      this.longTimer = window.setTimeout(() => {
        this.long = true;
        this.handlers.pressed(target, false);
        this.handlers.longPress?.(target);
      }, LONG_PRESS_MS);
    }
  };

  private move = (event: PointerEvent): void => {
    if (!this.target || event.pointerId !== this.pointerId) return;
    if (Math.hypot(event.clientX - this.x, event.clientY - this.y) > SLOP_DP) this.reset();
  };

  private up = (event: PointerEvent): void => {
    if (!this.target || event.pointerId !== this.pointerId) return;
    const target = this.target;
    const long = this.long;
    this.reset();
    if (long) return;
    this.handlers.pressed(target, true);
    window.setTimeout(() => this.handlers.pressed(target, false), PRESS_HOLD_MS);
    this.handlers.tap(target);
  };

  private cancel = (): void => this.reset();

  private reset(): void {
    window.clearTimeout(this.pressTimer);
    window.clearTimeout(this.longTimer);
    if (this.target) this.handlers.pressed(this.target, false);
    this.target = undefined;
    this.pointerId = -1;
  }
}

export interface HoldClaim {
  key: string;
  action: string;
  ms: number;
}

export interface HoldHandlers {
  claim(target: HTMLElement): HoldClaim | undefined;
  done(target: HTMLElement, claim: HoldClaim): void;
  released?(claim: HoldClaim): void;
}

export class HoldController {
  private target?: HTMLElement;
  private claimed?: HoldClaim;
  private pointerId = -1;
  private x = 0;
  private y = 0;
  private timer = 0;

  constructor(private readonly host: HTMLElement, private readonly handlers: HoldHandlers, private readonly selector = "[data-hold]") {}

  attach(): void {
    this.host.addEventListener("pointerdown", this.down);
    this.host.addEventListener("pointermove", this.move);
    this.host.addEventListener("pointerup", this.up);
    this.host.addEventListener("pointercancel", this.lost);
    this.host.addEventListener("pointerleave", this.lost);
  }

  detach(): void {
    this.host.removeEventListener("pointerdown", this.down);
    this.host.removeEventListener("pointermove", this.move);
    this.host.removeEventListener("pointerup", this.up);
    this.host.removeEventListener("pointercancel", this.lost);
    this.host.removeEventListener("pointerleave", this.lost);
    this.cancel();
  }

  cancel(): void {
    window.clearTimeout(this.timer);
    this.target?.removeAttribute("data-holding");
    this.target = undefined;
    this.claimed = undefined;
    this.pointerId = -1;
  }

  verify(): void {
    if (this.target && !this.valid()) this.cancel();
  }

  private valid(): boolean {
    const { target, claimed } = this;
    if (!target || !claimed || !this.host.isConnected || !target.isConnected) return false;
    if (target.hasAttribute("disabled") || !target.matches(this.selector)) return false;
    return this.handlers.claim(target)?.key === claimed.key;
  }

  private mine(event: PointerEvent): boolean {
    return !!this.target && event.pointerId === this.pointerId;
  }

  private down = (event: PointerEvent): void => {
    if (this.target) return this.cancel();
    if (!event.isPrimary) return;
    const target = event.composedPath().find((node) => node instanceof HTMLElement && node.matches(this.selector)) as HTMLElement | undefined;
    if (!target || target.hasAttribute("disabled")) return;
    const claim = this.handlers.claim(target);
    if (!claim) return;
    this.target = target;
    this.claimed = claim;
    this.pointerId = event.pointerId;
    this.x = event.clientX;
    this.y = event.clientY;
    target.toggleAttribute("data-holding", true);
    this.timer = window.setTimeout(this.complete, claim.ms);
  };

  private move = (event: PointerEvent): void => {
    if (this.mine(event) && Math.hypot(event.clientX - this.x, event.clientY - this.y) > SLOP_DP) this.cancel();
  };

  private up = (event: PointerEvent): void => {
    if (!this.mine(event)) return;
    const claim = this.claimed!;
    this.cancel();
    this.handlers.released?.(claim);
  };

  private lost = (event: PointerEvent): void => {
    if (this.mine(event)) this.cancel();
  };

  private complete = (): void => {
    const { target, claimed } = this;
    const valid = this.valid();
    this.cancel();
    if (valid && target && claimed) this.handlers.done(target, claimed);
  };
}
