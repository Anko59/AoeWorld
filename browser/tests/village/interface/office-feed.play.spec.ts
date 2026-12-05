import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test("office reports filter, link from a General and jump in both camera views", async ({
  page,
  request,
}) => {
  test.setTimeout(120_000);
  expect(
    (await request.post("/maps/reset?scenario=combat-statistics")).status(),
  ).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1#x=64&y=64&zoom=.65&renderer=webgl2");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await freshHud(page);
  const scene = page.locator("#scene");
  const actors: { owned: boolean; kind: string; x: number; y: number }[] =
    JSON.parse((await scene.getAttribute("data-actors")) ?? "[]");
  const general = actors.find(
    (actor) => actor.owned && actor.kind === "General",
  );
  if (!general) throw new Error("Missing General in the combat scene");
  await page.keyboard.press("p");

  await page.getByRole("button", { name: "Reports", exact: true }).click();
  const panel = page.getByRole("dialog", { name: "Office reports" });
  await expect(panel.getByRole("article").first()).toBeVisible({
    timeout: 20_000,
  });
  await panel.getByLabel("Track").selectOption("Army");
  await panel.getByLabel("Rank").selectOption("General");
  await expect(
    panel.getByRole("heading", { name: "General", exact: true }).first(),
  ).toBeVisible({ timeout: 40_000 });
  await panel.getByRole("button", { name: "Close" }).click();

  await page.mouse.click(general.x, general.y - 8);
  await expect(page.locator("#selection-name")).toHaveText("General");
  await page.getByRole("button", { name: "Offices", exact: true }).click();
  const card = page
    .getByRole("dialog", { name: "Offices" })
    .getByRole("article")
    .filter({
      has: page.getByRole("heading", { name: "General", exact: true }),
    });
  await expect(card.getByText("Last report")).toBeVisible();
  await card.getByRole("button", { name: "View reports" }).click();
  await expect(panel.getByLabel("Office")).toHaveValue(/General/);
  await panel.getByRole("button", { name: "Close" }).click();

  const map = page.locator("#minimap");
  for (const zoom of [".65", ".045"]) {
    await page.evaluate((zoom) => {
      location.hash = `x=20&y=20&zoom=${zoom}&renderer=webgl2`;
    }, zoom);
    await expect(map).toHaveAttribute("data-camera-x", "20");
    await page.getByRole("button", { name: "Reports", exact: true }).click();
    await panel.getByLabel("Alerts only").check();
    const attack = panel
      .getByRole("article")
      .filter({ hasText: "Attack on your forces" })
      .first();
    await expect(attack).toHaveAttribute("data-alert", "Attacked", {
      timeout: 20_000,
    });
    const jump = attack.getByRole("button", { name: /Jump to/ });
    const target = await jump.getAttribute("data-location");
    const [x, y] = target?.split(",") ?? [];
    if (!x || !y) throw new Error("Missing attack location");
    await jump.click();
    await expect(panel).toBeHidden();
    await expect(map).toHaveAttribute("data-camera-x", x);
    await expect(map).toHaveAttribute("data-camera-y", y);
  }
  expect((await request.get("/match/office-reports")).status()).toBe(401);
});
