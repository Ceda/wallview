import { adoptStyles, LitElement, unsafeCSS } from "lit";
import { loadFailed } from "./src/version";

let sheets;
let pending;
let attempts = 0;
const waiting = new Set();

function crc32(bytes) {
  let crc = -1;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
  }
  return ~crc >>> 0;
}

async function readStyles(signal) {
  const response = await fetch(new URL(__STYLE_FILE__, import.meta.url), { signal, integrity: __STYLE_INTEGRITY__ });
  if (!response.ok) throw new Error("WallView stylesheet unavailable");
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes.length !== __STYLE_LENGTH__ || crc32(bytes) !== __STYLE_CRC__) throw new Error("Invalid WallView stylesheet");
  const parts = new TextDecoder().decode(bytes).split(__STYLE_SEPARATOR__);
  if (parts.length !== __STYLE_COUNT__ || parts.includes("")) throw new Error("Invalid WallView sheets");
  return parts.map(unsafeCSS);
}

async function fetchStyles() {
  const controller = new AbortController();
  let timer;
  const deadline = new Promise((_, reject) => {
    timer = setTimeout(() => {
      controller.abort();
      reject(new Error("WallView stylesheet timeout"));
    }, 10000);
  });
  try {
    sheets = await Promise.race([readStyles(controller.signal), deadline]);
    for (const element of waiting) element.requestUpdate();
    waiting.clear();
    return sheets;
  } finally {
    clearTimeout(timer);
  }
}

export function loadStyles() {
  return pending ??= fetchStyles().catch(error => {
    if (++attempts < 2) pending = undefined;
    else waiting.clear();
    throw error;
  });
}

export class StyledElement extends LitElement {
  #styled = false;

  static finalizeStyles() {
    return [];
  }

  connectedCallback() {
    super.connectedCallback();
    if (!this.#styled) this.requestUpdate();
  }

  disconnectedCallback() {
    waiting.delete(this);
    super.disconnectedCallback();
  }

  #fail() {
    loadFailed(this.renderRoot, "styles");
    return super.scheduleUpdate();
  }

  shouldUpdate(changes) {
    return this.#styled && super.shouldUpdate(changes);
  }

  scheduleUpdate() {
    if (this.#styled) return super.scheduleUpdate();
    if (attempts >= 2) return this.#fail();
    if (!sheets) {
      this.renderRoot.textContent = "Loading WallView…";
      return loadStyles().then(() => this.scheduleUpdate(), () => {
        if (this.isConnected && attempts < 2) waiting.add(this);
        return this.#fail();
      });
    }
    this.renderRoot.textContent = "";
    try {
      adoptStyles(this.renderRoot, this.constructor.styles.map(index => sheets[index]));
    } catch {
      return this.#fail();
    }
    this.#styled = true;
    return super.scheduleUpdate();
  }
}
