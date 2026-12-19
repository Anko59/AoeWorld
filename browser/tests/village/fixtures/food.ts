import type { Page } from "@playwright/test";

// Food per game minute, pinned independently of the HUD to the simulation's
// price weights (UnitKind::food_upkeep_weight).
export const scoutUpkeep = 3;
export const militiaUpkeep = 2;

// These scenarios keep their one starting scout and never add another
// military unit. Read both counters from the same HUD update.
export async function foodBeforeScoutUpkeep(page: Page): Promise<number> {
  return page.locator("#stockpile-food").evaluate((food, rate) => {
    const clock = document.getElementById("game-clock")?.textContent;
    if (!clock || !food.textContent) throw new Error("Food HUD is missing");
    const [minutes, seconds] = clock.split(":");
    const elapsed = Number(minutes) * 60 + Number(seconds);
    const paid = Math.floor((elapsed * rate) / 60);
    return Number(food.textContent) + paid;
  }, scoutUpkeep);
}
