import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("the provincial crew repairs a damaged tower as works resume", async ({
  page,
  request,
}, testInfo) => {
  test.setTimeout(110_000);
  const { gameAssets } = await import("../../game-assets.js");
  await gameAssets(page);
  expect(
    (await request.post("/maps/reset?scenario=province-works")).status(),
  ).toBe(204);
  await page.goto(
    "/?play=1&scenario=province-works#x=92&y=101&zoom=.55&renderer=webgl2",
  );
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 45_000,
  });
  type Actor = {
    id: number;
    kind: string;
    x: number;
    y: number;
    selected: boolean;
  };
  const actors = async (): Promise<Actor[]> =>
    JSON.parse(
      (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
    );
  const select = async (target: (actor: Actor) => boolean) => {
    await expect(async () => {
      await freshHud(page);
      const actor = (await actors()).find(target);
      if (!actor) throw new Error("Works building has not rendered");
      await page.mouse.click(actor.x, actor.y - 8);
      await freshHud(page);
      expect((await actors()).find((a) => a.id === actor.id)?.selected).toBe(
        true,
      );
    }).toPass({ timeout: 20_000 });
  };
  await select((actor) => actor.kind === "WatchTower");
  const tower = (await actors()).find((actor) => actor.selected);
  const hp = page.locator("#building-hp");
  const readHp = async () =>
    (await hp.textContent())
      ?.match(/(\d+) \/ (\d+) HP/)
      ?.slice(1)
      .map(Number);
  const damaged = await readHp();
  expect(damaged?.[0]).toBeLessThan(damaged?.[1] ?? 0);
  await page.waitForTimeout(1000); // Hold the damage reading in the recording.
  await select((actor) => actor.kind === "Castle");
  const speed = page.getByRole("slider", { name: "Building speed" });
  await expect(speed).toHaveValue("0");
  await speed.press("End");
  await expect(speed).toHaveValue("100");
  await page.waitForTimeout(1000); // Show the Castle order before returning to the tower.
  await select((actor) => actor.id === tower?.id);
  await expect
    .poll(async () => (await readHp())?.[0], { timeout: 45_000 })
    .toBe(damaged?.[1]);
  await expect
    .poll(
      async () => (await actors()).some((actor) => actor.kind === "StoneGate"),
      { timeout: 25_000 },
    )
    .toBe(true);
  const screenshot = testInfo.outputPath("restored-tower.png");
  await page.screenshot({ path: screenshot });
  await testInfo.attach("restored tower", { path: screenshot });
  await page.waitForTimeout(3000); // Hold the restored tower and gate in view.
});
