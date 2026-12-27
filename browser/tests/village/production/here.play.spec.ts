import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { playerState, productionFixture } from "./fixture.js";
import { gameAssets } from "../../game-assets.js";
import { fallbackTest, forceWebGl } from "../../rendering/backends.js";
import { openTab } from "../../rendering/fixtures/cockpit-tabs.js";
import { sint, uint } from "../input/fixture.js";

/** Its code in the unit table. */
const MAN_AT_ARMS = 7;
const unit = (page: Page, kind: string) =>
  page
    .getByRole("group", { name: "Unit type" })
    .getByRole("button", { name: kind, exact: true });
const men = (page: Page) => page.getByLabel("Number of men", { exact: true });
const raise = (page: Page) =>
  page.getByRole("button", { name: "Raise the army" });
const status = (page: Page) => page.locator("#units-here-status");
async function setPlace(page: Page) {
  await page.getByRole("button", { name: "Set the place" }).click();
  await page.mouse.click(635, 345);
  await expect(status(page)).toContainText("gather at the flag");
}

fallbackTest(
  "Units here shows the price it then pays, and the army gathers without touching the rally point",
  async ({ page, request }) => {
    fallbackTest.setTimeout(120_000);
    expect(
      (await request.post("/maps/reset?scenario=feudal-military")).status(),
    ).toBe(204);
    await forceWebGl(page);
    await gameAssets(page);
    // The last match ended with Men-at-Arms; this one trains Militia again.
    await page.addInitScript(
      (kept) => localStorage.setItem("aoeworld.army", kept),
      JSON.stringify({ men: 7, mix: [[MAN_AT_ARMS, 1, "Man-at-Arms"]] }),
    );
    await page.goto("/?play=1#x=128&y=128&zoom=.04");
    await expect(page.locator("#playground")).toHaveAttribute(
      "data-renderer",
      "webgl2",
      { timeout: 30_000 },
    );
    await expect(page.locator("#connection")).toHaveText("connected");
    await openTab(page, "train");
    await expect(page.locator("#army-mix li")).toHaveText([/7 Militia/]);
    await men(page).fill("3");
    // The current authoritative Militia table charges 50 food and 20 gold.
    const price = page.locator("#army-price");
    await expect(price.getByTitle("food")).toHaveText("150");
    await expect(price.getByTitle("gold")).toHaveText("60");
    await expect(price).toContainText(/a minute · food lasts/);
    await page.getByRole("button", { name: "Set the place" }).click();
    await page.mouse.click(200, 600);
    await expect(status(page)).toHaveText("That ground is outside the map.");
    await expect(raise(page)).toBeDisabled();
    // North of the village: enemies of this scenario stand south of it.
    await setPlace(page);
    await raise(page).click();
    // 150 for the men; the soldiers of the scenario eat a little meanwhile.
    const food = async () =>
      Number(await page.locator("#stockpile-food").textContent());
    await expect.poll(food).toBeLessThanOrEqual(9850);
    expect(await food()).toBeGreaterThan(9830);
    await expect(page.locator("#stockpile-gold")).toHaveText("9940");
    await expect(page.locator("#army-orders li")).toContainText(
      "0 of 3 trained",
    );
    await expect(page.locator("#strategic-scene")).toHaveAttribute(
      "data-army-places",
      "1",
    );
    await expect(status(page)).toHaveText("The army of 3 is complete.", {
      timeout: 80_000,
    });
    await expect(page.locator("#army-orders")).toBeHidden();
    await expect(page.locator(".cockpit-army")).toContainText("Militia: 3");
    await page.evaluate(() => {
      location.hash = "x=122&y=131&zoom=.6";
    });
    await expect(page.locator("#scene")).toHaveAttribute("data-lod", "sprites");
    await expect
      .poll(async () => {
        const actors = JSON.parse(
          (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
        ) as { kind: string; x: number; y: number }[];
        const barracks = actors.find((a) => a.kind === "Barracks");
        if (!barracks) return false;
        await page.mouse.click(barracks.x, barracks.y);
        return page.locator("#selection").getAttribute("data-kind");
      })
      .toBe("Barracks");
    await expect(page.locator("#scene")).not.toHaveAttribute(
      "data-rally-point",
      /.+/,
    );
  },
);

test("Units here orders any number of a kept mix and shows and cancels what is under way", async ({
  page,
}) => {
  const { commands, update, send } = await productionFixture(page, [
    { id: 1, kind: 6, x: 8191, y: 8186 },
    { id: 2, kind: 10, x: 8197, y: 8186 },
  ]);
  update(playerState(1, 2 ** 2, 4, 100));
  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await openTab(page, "train");
  await unit(page, "Militia").click();
  await unit(page, "Archer").click();
  await page.getByRole("button", { name: "More Militia" }).click();
  await men(page).fill("1500");
  const mix = page.locator("#army-mix li");
  await expect(mix).toHaveText([/1,000 Militia/, /500 Archer/]);
  // The units stay in sight while the number is typed anew.
  await men(page).fill("");
  await expect(mix).toHaveText([/Militia/, /Archer/]);
  await men(page).fill("1500");
  await expect(mix).toHaveText([/1,000 Militia/, /500 Archer/]);
  await expect(raise(page)).toBeDisabled();
  await setPlace(page);
  await raise(page).click();
  await expect(status(page)).toHaveText("The army of 1,500 is being raised.");
  const orders = commands.filter((c) => c[0] === 64);
  expect(orders).toHaveLength(1);
  const [militia, archer] = await mix.evaluateAll((rows) =>
    rows.map((row) => row.getAttribute("data-kind")),
  );
  expect([militia, archer]).toEqual(["Militia", "Archer"]);
  const tail = [...(orders[0] ?? [])].slice(-6);
  expect([tail[1], tail[2], tail[4], tail[5]]).toEqual([
    ...uint(1000),
    ...uint(500),
  ]);
  // No producer is told to rally or to train: the server does it.
  expect(commands.some((c) => c[0] === 20 || c[0] === 5)).toBe(false);

  const place = [...sint(8_390_000), ...sint(8_390_000)];
  const line = [tail[0] ?? 0, ...uint(1000), ...uint(120), 10];
  send([21, 1, 4, ...place, 1, ...line, 3, 1]);
  const row = page.locator("#army-orders li");
  await expect(row).toContainText("120 of 1,000 trained");
  await expect(row).toContainText(
    "10 in training · waits for gold · under a General",
  );
  // The form makes room for the progress and the units until it is asked for.
  await expect(raise(page)).toBeHidden();
  await expect(men(page)).toBeHidden();
  await expect(unit(page, "Militia")).toHaveAttribute("aria-pressed", "false");
  await page.getByRole("button", { name: "Raise another army" }).click();
  await expect(men(page)).toBeFocused();
  await expect(mix).toHaveCount(2);
  await expect(raise(page)).toBeVisible();
  await row.getByRole("button", { name: "Cancel" }).click();
  await expect
    .poll(() => commands.filter((c) => c[0] === 65).map((c) => c[2]))
    .toEqual([4]);
  send([21, 0]);
  await expect(status(page)).toHaveText("The order is cancelled.");

  // The connection is lost while the form is folded, and the order is over
  // when it is back: the whole form is there again.
  send([21, 1, 5, ...place, 1, ...line, 3, 1]);
  await expect(men(page)).toBeHidden();
  await page.evaluate(() => {
    const { aoeNavigation } = window as unknown as {
      aoeNavigation: { production: { reset(world: boolean): void } };
    };
    aoeNavigation.production.reset(true);
  });
  await expect(men(page)).toBeVisible();

  await page.reload();
  await openTab(page, "train");
  await expect(men(page)).toHaveValue("1500");
  await expect(mix).toHaveCount(2);
});
