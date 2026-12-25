import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";

type Actor = {
  id: number;
  kind: string;
  x: number;
  y: number;
  owned: boolean;
  selected: boolean;
  task: string;
};

async function actors(page: Page): Promise<Actor[]> {
  return JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  );
}

async function select(page: Page, kind: string, lift = 0) {
  await expect(async () => {
    await freshHud(page);
    const found = (await actors(page)).find(
      (actor) => actor.owned && actor.kind === kind,
    );
    if (!found) throw new Error(`${kind} is outside the camera`);
    await page.mouse.click(found.x, found.y - lift);
    await freshHud(page);
    expect((await actors(page)).find((actor) => actor.selected)?.id).toBe(
      found.id,
    );
  }).toPass({ timeout: 20_000, intervals: [300] });
}

async function open(page: Page, scenario: string, camera = "") {
  expect(
    (await page.request.post(`/maps/reset?scenario=${scenario}`)).status(),
  ).toBe(204);
  // Changing the fragment alone would keep the previous game connection.
  await page.goto(`/?play=1&scenario=${scenario}${camera}`);
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 45_000,
  });
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-frame",
    /^[1-9]\d*$/,
    { timeout: 30_000 },
  );
}

test.use({
  viewport: { width: 1280, height: 720 },
  video: { mode: "on", size: { width: 1280, height: 720 } },
});

test("the General panel moves the army and the Town Center panel manages workers", async ({
  page,
}) => {
  test.setTimeout(180_000);
  await gameAssets(page);

  await open(page, "general-army", "#x=106&y=128&zoom=0.5&renderer=webgl2");
  await select(page, "Castle");
  await page.locator("#train-general").click();
  await expect
    .poll(
      async () =>
        (await actors(page)).some((actor) => actor.kind === "General"),
      { timeout: 35_000 },
    )
    .toBe(true);
  await select(page, "General", 8);
  await expect(page.locator("#steward-status")).toContainText(
    /[1-9]\d* soldiers/,
  );
  const startingPositions = new Map(
    (await actors(page))
      .filter((actor) => actor.owned && actor.kind === "Militia")
      .map((actor) => [actor.id, actor]),
  );
  await page.mouse.click(1000, 280, { button: "right" });
  await expect(page.locator("#general-marching")).toHaveAttribute(
    "aria-current",
    "true",
  );
  // Tasks come with each update, places with each drawn picture. A slow machine
  // draws one in five seconds, which is the whole march: the soldier seen moving
  // must be drawn elsewhere, then or later.
  const marching = new Set<number>();
  await expect
    .poll(
      async () =>
        (await actors(page)).some((actor) => {
          const start = startingPositions.get(actor.id);
          if (!start) return false;
          if (actor.task === "Moving") marching.add(actor.id);
          return (
            marching.has(actor.id) &&
            Math.hypot(actor.x - start.x, actor.y - start.y) > 15
          );
        }),
      { timeout: 20_000, intervals: [100, 250, 500] },
    )
    .toBe(true);

  await open(page, "steward-throughput", "#zoom=.28&renderer=webgl2");
  await centerVillage(page);
  // Frame the Town Center together with the wood line to its southeast.
  await page.locator("#minimap").evaluate((map) => {
    const x = Number(map.getAttribute("data-camera-x")) + 12;
    const y = Number(map.getAttribute("data-camera-y")) + 12;
    location.hash = `x=${x}&y=${y}&zoom=.28&renderer=webgl2`;
  });
  await select(page, "Steward", 8);
  const town = (await actors(page)).find(
    (actor) => actor.owned && actor.kind === "TownCenter",
  );
  expect(town).toBeDefined();
  if (!town) throw new Error("Town Center is outside the camera");
  await page.locator("#garrison").click();
  await page.mouse.click(town.x, town.y, { button: "right" });
  await select(page, "TownCenter");
  await expect(page.locator("#steward-domain")).toHaveAttribute(
    "data-active",
    "true",
    { timeout: 20_000 },
  );
  await expect(page.locator("#steward-status")).toContainText(
    /[1-9]\d*\/100 villagers managed/,
  );
  await expect
    .poll(async () =>
      (await actors(page)).some(
        (actor) =>
          actor.owned &&
          actor.kind === "Villager" &&
          ["Gathering", "Carrying", "Returning to drop-off"].includes(
            actor.task,
          ),
      ),
    )
    .toBe(true);
});
