import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

type Actor = { id: number; kind: string; owned: boolean; hp: number };

async function actors(page: Page): Promise<Actor[]> {
  const raw = await page.locator("#scene").getAttribute("data-actors");
  return JSON.parse(raw ?? "[]") as Actor[];
}

test("the Rust opponent repels an incursion and attacks the raiders' Town Center", async ({
  page,
  request,
}) => {
  test.setTimeout(100_000);
  expect((await request.post("/maps/reset?scenario=ai-raid")).status()).toBe(
    204,
  );
  await gameAssets(page, true);
  await page.goto("/?play=1#x=138&y=103&zoom=.65");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 40_000,
  });
  await freshHud(page);
  const start = await actors(page);
  const center = start.find((a) => a.owned && a.kind === "TownCenter");
  const raiders = start.filter(
    (a) => a.owned && (a.kind === "Militia" || a.kind === "Archer"),
  );
  if (!center) throw new Error("Missing the human Town Center");
  expect(raiders).toHaveLength(2);
  await page.locator("#unpause-game").click();

  await expect
    .poll(
      async () =>
        (await actors(page)).filter(
          (a) => a.hp > 0 && raiders.some((raider) => raider.id === a.id),
        ).length,
      { timeout: 25_000 },
    )
    .toBe(0);
  await expect
    .poll(
      async () =>
        (await actors(page)).find((a) => a.id === center.id)?.hp ?? center.hp,
      { timeout: 45_000 },
    )
    .toBeLessThan(center.hp);
  await expect(page.locator("#game-error")).toBeHidden();
});
