import type { HomeAssistant } from "./hass";
import type { StrategyConfig } from "./strategy";

export class WallViewStrategy extends HTMLElement {
  static async generate(config: StrategyConfig, hass: HomeAssistant) {
    const { generateDashboard } = await import("./strategy");
    return generateDashboard(config, hass);
  }
}
