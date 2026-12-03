import { expect, type Page } from "@playwright/test";
import { fallbackTest as test, forceCanvas } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";
import { observeOrders, required } from "./roster-orders.js";

type Actor = {
  id: number;
  kind: string;
  owned: boolean;
  selected: boolean;
  x: number;
  y: number;
  hp: number;
  task: string;
};
async function actors(page: Page): Promise<Actor[]> {
  return JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  ) as Actor[];
}

async function centerCoast(page: Page) {
  await page.locator("#minimap").evaluate((map) => {
    const x = Number(map.getAttribute("data-camera-x"));
    const y = Number(map.getAttribute("data-camera-y"));
    // The coastal fixture places the Dock southeast of the Town Center.
    location.hash = `x=${x + 13}&y=${y - 3}&zoom=.4`;
  });
  await expect
    .poll(async () => {
      const dock = (await actors(page)).find((a) => a.kind === "Dock");
      return dock ? Math.abs(dock.x - 800) : Infinity;
    })
    .toBeLessThan(50);
  await freshHud(page);
}

async function select(page: Page, actor: Actor) {
  await expect(async () => {
    const current = (await actors(page)).find((a) => a.id === actor.id);
    if (!current)
      throw new Error(`${actor.kind} ${actor.id} is outside the view`);
    await page.mouse.click(current.x, current.y);
    await expect
      .poll(async () => (await actors(page)).find((a) => a.selected)?.id, {
        timeout: 1_000,
        message: `select ${actor.kind} ${actor.id}`,
      })
      .toBe(actor.id);
  }).toPass({ timeout: 10_000 });
}

test.use({ viewport: { width: 1600, height: 900 } });

test("a Fishing Ship builds and works a Fish Trap in the Imperial Age", async ({
  page,
  request,
}) => {
  test.setTimeout(120_000);
  await forceCanvas(page);
  await gameAssets(page, true);
  const command = await observeOrders(page);
  expect(
    (await request.post("/maps/reset?scenario=content-roster")).status(),
  ).toBe(204);
  await page.goto("/?play=1#zoom=.4");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page);
  await centerCoast(page);
  await expect
    .poll(async () =>
      (await actors(page)).some((a) => a.owned && a.kind === "Dock"),
    )
    .toBe(true);
  const dock = required(
    (await actors(page)).find((a) => a.kind === "Dock"),
    "Dock",
  );
  await select(page, dock);
  expect(
    await command(5, dock.id, () => page.locator("#train-villager").click()),
  ).toBe(3);
  await expect
    .poll(async () =>
      (await actors(page)).some((a) => a.owned && a.kind === "FishingShip"),
    )
    .toBe(true);
  const ship = required(
    (await actors(page)).find((a) => a.kind === "FishingShip"),
    "Fishing Ship",
  );
  await select(page, ship);
  await page.locator("#build-fish-trap").click();
  const scene = page.locator("#scene");
  const water = { x: ship.x + 128, y: ship.y + 64 };
  await page.mouse.move(water.x, water.y);
  await expect(scene).toHaveAttribute("data-placement-valid", "true");
  await page.mouse.click(water.x, water.y);
  let trap: Actor | undefined;
  await expect
    .poll(async () => {
      trap = (await actors(page)).find(
        (a) => a.owned && a.kind === "FishTrap" && a.hp >= 250,
      );
      return trap?.id;
    })
    .toBeTruthy();
  const completed = required(trap, "completed Fish Trap");
  // The Fishing Ship is on top of the completed trap. Clear the trap's
  // footprint through a normal move so the building underneath can be picked.
  await page.locator("#move-units").click();
  await command(2, ship.id, () =>
    page.mouse.click(completed.x + 72, completed.y - 36),
  );
  await expect
    .poll(async () => {
      const vessel = (await actors(page)).find((a) => a.id === ship.id);
      return vessel
        ? Math.hypot(vessel.x - completed.x, vessel.y - completed.y)
        : 0;
    })
    .toBeGreaterThan(40);
  await select(page, completed);
  await expect(page.locator("#selection-name")).toHaveText("Fish Trap");
  await expect(page.locator("#building-status")).toContainText(
    /\d+ food remaining/,
  );
  await select(
    page,
    required(
      (await actors(page)).find((a) => a.id === ship.id),
      "Fishing Ship",
    ),
  );
  await page.mouse.click(completed.x, completed.y, { button: "right" });
  await expect
    .poll(async () => (await actors(page)).find((a) => a.id === ship.id)?.task)
    .toMatch(/Fishing|Returning|Carrying/);
  await expect(page.locator("#workers-food")).toHaveText("1");
});
