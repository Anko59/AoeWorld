import { expect, type Page, type Response } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

type Actor = {
  id: number;
  kind: string;
  owned: boolean;
  x: number;
  y: number;
  hp: number;
};
const actors = async (page: Page): Promise<Actor[]> =>
  JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  );

test("a real fight reports replacement value and the selected soldier's kills", async ({
  page,
  request,
}, info) => {
  test.setTimeout(90_000);
  expect(
    (await request.post("/maps/reset?scenario=combat-statistics")).status(),
  ).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1#x=64&y=64&zoom=.65");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await freshHud(page);
  const present = await actors(page);
  const paladin = present.find((a) => a.owned && a.kind === "Paladin");
  const general = present.find((a) => a.owned && a.kind === "General");
  const foe = present.find((a) => !a.owned && a.kind === "Militia");
  if (!paladin || !foe || !general)
    throw new Error("Combat scenario actors missing");

  // A visible enemy shows its own kills and razes in the centre, before the fight.
  await page.mouse.click(foe.x, foe.y);
  await expect(page.locator("#selection-name")).toHaveText("Militia");
  for (const stat of ["kills", "razes"]) {
    const total = page.locator(`#selection-record [title="${stat}"] b`);
    await expect(total).toBeVisible();
    await expect(total).toHaveText("0", { timeout: 30_000 });
  }
  await expect(page.locator('#selection-record [title="value"]')).toBeHidden();
  await page.getByRole("tab", { name: "Details" }).click();
  const stats = page.locator("#selection-stats");
  await expect(stats).toBeVisible();
  await expect(stats).toContainText("Armour");
  await expect(stats).not.toContainText("Cost");
  const samples: {
    request: number;
    response: number;
    payload: number;
    status: number;
  }[] = [];
  const sample = async (response: Response) => {
    if (new URL(response.url()).pathname !== "/match/combat-statistics") return;
    const sizes = await response.request().sizes();
    samples.push({
      request: sizes.requestHeadersSize + sizes.requestBodySize,
      response: sizes.responseHeadersSize + sizes.responseBodySize,
      payload: sizes.responseBodySize,
      status: response.status(),
    });
  };
  page.on("response", sample);
  await page.mouse.click(paladin.x, paladin.y);
  await expect(page.locator("#selection-name")).toHaveText("Paladin");
  await expect(page.locator("#unit-record")).toBeVisible();
  await expect(page.locator("#unit-record")).toContainText("0 kills");
  await page.keyboard.press("p");
  // The battle summary lives under Details; Overview shows the record cells.
  await page.getByRole("tab", { name: "Details" }).click();
  const battle = page.locator("#selection-battle");
  await expect(battle).toBeVisible();
  await expect(battle).toContainText("Your side");
  await expect(battle).toContainText("Visible enemy");
  await expect(battle).toContainText(/\d+% HP/);
  await expect(page.locator("#unit-record")).toContainText(/[1-9]\d* kills/, {
    timeout: 30_000,
  });
  await expect(page.locator('#selection-record [title="kills"] b')).toHaveText(
    /^[1-9]/,
  );
  await expect(page.locator('#selection-record [title="dealt"] b')).toHaveText(
    /^[1-9]/,
  );
  await expect(
    page.locator("#selection-stats .victims .art-icon").first(),
  ).toBeVisible();
  await expect(battle).toContainText(/[1-9]\d* lost/);
  await page.keyboard.press("p");
  await expect
    .poll(() => samples.some((sample) => sample.status === 204))
    .toBe(true);
  // A reply that comes as the page closes has no sizes and would fail the test.
  page.off("response", sample);
  info.annotations.push({
    type: "stats HTTP bytes",
    description: JSON.stringify(samples),
  });
  await freshHud(page);
  const stoppedGeneral = (await actors(page)).find(
    (actor) => actor.id === general.id,
  );
  if (!stoppedGeneral) throw new Error("General left the fight");
  await page.mouse.click(stoppedGeneral.x, stoppedGeneral.y);
  await page.getByRole("tab", { name: "Details" }).click();
  await expect(page.locator("#general-battle")).toBeVisible();
  await expect(page.locator("#general-battle")).toContainText("Visible enemy");

  const token = await page.evaluate(() =>
    localStorage.getItem("aoeworld.resume-token"),
  );
  if (!token) throw new Error("Missing controller token");
  const endpoint = "/match/combat-statistics";
  const response = await request.post(endpoint, {
    headers: { "X-AoeWorld-Controller-Token": token },
    data: { selected: [foe.id] },
  });
  // A visible enemy answers with its record; one that fell or left sight is refused.
  expect([200, 404]).toContain(response.status());
  expect(
    (
      await request.post(endpoint, { data: { selected: [paladin.id] } })
    ).status(),
  ).toBe(401);
  const headers = { "X-AoeWorld-Controller-Token": token };
  const group = await request.post(endpoint, {
    headers,
    data: { selected: Array<number>(4097).fill(paladin.id) },
  });
  expect(group.status()).toBe(200);
  const selection = group.headers()["x-aoeworld-selection"];
  expect(selection).toBeTruthy();
  const repeat = await request.post(endpoint, { headers, data: { selection } });
  expect(repeat.status()).toBe(200);
  expect(await repeat.json()).toEqual(await group.json());
  expect(
    (
      await request.post(endpoint, { headers, data: { selection: "0" } })
    ).status(),
  ).toBe(410);
});

test("the far-view alert keeps its fight summary when jumping to it", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  expect(
    (await request.post("/maps/reset?scenario=combat-statistics")).status(),
  ).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1#x=12&y=12&zoom=.045");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await freshHud(page);
  await page.keyboard.press("p");
  await expect(page.locator("#strategic-views [data-alert]")).toBeEnabled();
  const battle = page.locator("#alert-battle");
  await expect(battle).toBeVisible();
  await expect(battle).toContainText("Visible enemy");
  await page.locator("#strategic-views [data-alert]").click();
  await expect(battle).toContainText("Your side");
});

test("a fallen selection gets the final kill from its projectile", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  expect(
    (
      await request.post("/maps/reset?scenario=combat-statistics-projectile")
    ).status(),
  ).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1#x=64&y=64&zoom=.65");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await freshHud(page);
  const cannon = (await actors(page)).find(
    (actor) => actor.owned && actor.kind === "BombardCannon",
  );
  if (!cannon) throw new Error("Combat scenario cannon missing");
  await page.mouse.click(cannon.x, cannon.y);
  await expect(page.locator("#unit-record")).toContainText("0 kills");
  await page.keyboard.press("p");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-projectiles",
    /^[1-9]/,
  );
  await page.keyboard.press("Delete");
  await expect
    .poll(
      async () =>
        (await actors(page)).find((actor) => actor.id === cannon.id)?.hp ?? 0,
    )
    .toBe(0);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-projectiles",
    /^[1-9]/,
  );
  await page.mouse.click(100, 150);

  await expect(page.locator("#selection")).toHaveAttribute("data-count", "0");
  await expect(page.locator("#fallen-record")).toBeVisible();
  await expect(page.locator("#fallen-record")).toContainText(
    "Bombard Cannon lost",
  );
  await expect(page.locator("#fallen-record")).toContainText("1 kills");
});
