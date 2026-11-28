import type { Page } from "@playwright/test";

// These scenarios keep their one starting scout and never add another
// military unit. Read both counters from the same HUD update.
export async function foodBeforeScoutUpkeep(page: Page): Promise<number> {
  return page.locator("#stockpile-food").evaluate((food) => {
    const clock = document.getElementById("game-clock")?.textContent;
    if (!clock || !food.textContent) throw new Error("Food HUD is missing");
    return Number(food.textContent) + Number(clock.split(":")[0]);
  });
}
