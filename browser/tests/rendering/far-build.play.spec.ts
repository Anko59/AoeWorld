import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { forceWebGl } from "./backends.js";
import { fiveVillagerFixture } from "../village/fixtures/village.js";
import { openTab } from "./fixtures/cockpit-tabs.js";

test("far construction spends real stock through the ordinary validated build order", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await forceWebGl(page);
  await gameAssets(page);
  await page.goto("/?play=1#x=128&y=128&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  const population = page.locator("#population");
  // Before the first village snapshot the HUD reads "0/0"; a cap of zero is
  // not a measurement, so wait for the owner's real population cap. The cap
  // comes from the very read that matched: matching with one call and reading
  // the text with another let a HUD refresh between them hand back a cap of 0
  // (CI: expected /5$ while the HUD showed 4/15 and then 4/20).
  let beforeCap = 0;
  await expect
    .poll(async () => {
      const cap = /^\d+\/([1-9]\d*)$/.exec(
        (await population.textContent()) ?? "",
      )?.[1];
      beforeCap = Number(cap ?? 0);
      return beforeCap;
    })
    .toBeGreaterThan(0);
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.mouse.move(650, 380);
  await expect(page.locator("#far-footprint")).toHaveAttribute(
    "data-valid",
    "true",
  );
  await page.mouse.click(650, 380);
  await expect(page.locator("#far-building")).toContainText(
    "Accepted 1 building order",
  );
  await expect(page.locator("#stockpile-wood")).toHaveText("9975");
  await expect(population).toHaveText(new RegExp(`/${beforeCap + 5}$`), {
    timeout: 35_000,
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
});

test("disconnect clears an unacknowledged far build without requiring Welcome or reload", async ({
  page,
}) => {
  await gameAssets(page, true);
  await forceWebGl(page);
  let disconnect: (() => void) | undefined;
  await fiveVillagerFixture(page, (bytes, socket) => {
    if (bytes[0] === 8)
      disconnect = () =>
        socket.close({ code: 1011, reason: "Test connection reset" });
  });
  await page.goto("/?play=1#x=8192&y=8192&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.mouse.click(700, 340);
  await expect(page.locator("#far-building")).toContainText("Submitting");
  await page.routeWebSocket("**/game/ws", (socket) =>
    socket.onMessage(() => {}),
  );
  if (!disconnect) throw new Error("Missing unacknowledged build");
  disconnect();
  await expect(page.locator("#far-building")).toContainText("not confirmed");
  await expect(page.locator("#far-building")).not.toContainText("Submitting");
});

test("far placement sends a row of orders while acknowledgements are outstanding", async ({
  page,
}) => {
  await gameAssets(page, true);
  await forceWebGl(page);
  let received = 0;
  await fiveVillagerFixture(page, (bytes) => {
    if (bytes[0] === 8) received++;
  });
  await page.goto("/?play=1#x=8192&y=8192&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.keyboard.down("Shift");
  try {
    for (let n = 0; n < 24; n++) {
      await page.mouse.click(700 + (n % 8) * 5, 320 + Math.floor(n / 8) * 6);
    }
  } finally {
    await page.keyboard.up("Shift");
  }
  await expect.poll(() => received).toBe(24);
});
