import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { battle, type Hit } from "./battle.js";

// The far view at 500 tiles across: a blow in view and one far off to the east.
const far = "x=8192.5&y=8192.5&zoom=.04";
const scout = { id: 0, x: 8192.5, y: 8192.5 };
const foreign = (tick: number): Hit => [900, tick];

test("an attack is a numbered pin and a feed row, an off-screen one an edge marker, and Go moves the camera there", async ({
  page,
}) => {
  test.setTimeout(90_000);
  const near = { id: 2, x: 8300.5, y: 8240.5 };
  const east = { id: 3, x: 9600.5, y: 8192.5 };
  const game = await battle(page, far, [scout, near, east]);
  await expect(page.locator("#strategic-scene")).toBeVisible();
  await expect(page.locator("#reports-feed")).toBeHidden();

  game.send({ units: [{ ...near, hit: foreign(game.next()) }] });
  const feed = page.locator("#reports-feed");
  await expect(feed).toBeVisible();
  const rows = feed.locator("li");
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText("1. Your units attacked");
  await expect(rows.first()).toContainText("0:0");
  await expect(rows.first().getByRole("button", { name: /Go/ })).toBeVisible();
  const pin = page.locator(".report-pin:not([hidden])");
  await expect(pin).toHaveCount(1);
  await expect(pin.locator(".pin-number")).toHaveText("1");
  await expect(pin).toHaveClass(/pulse/);
  const box = await pin.locator(".pin-body").boundingBox();
  expect(box?.width).toBe(28);

  // Far from the others, so a second report, and the newest takes number 1.
  game.send({ units: [{ ...east, hit: foreign(game.next()) }] });
  await expect(rows).toHaveCount(2);
  await expect(rows.first()).toContainText("1.");
  await expect(rows.nth(1)).toContainText("2.");
  const edge = page.locator(".report-edge:not([hidden])");
  await expect(edge).toHaveCount(1);
  await expect(edge).toContainText("1. Under attack");
  const edgeBox = await edge.locator("span").boundingBox();
  expect((edgeBox?.x ?? 0) + (edgeBox?.width ?? 9e9)).toBeLessThanOrEqual(1280);
  await expect(
    page.locator(".report-pin:not([hidden]) .pin-number"),
  ).toHaveText("2");

  // Go on the second row moves to the near blow at the zoom the camera has.
  await rows
    .nth(1)
    .getByRole("button", { name: /Go/ })
    .click({ timeout: 3000 });
  const minimap = page.locator("#minimap");
  await expect(minimap).toHaveAttribute("data-camera-x", String(near.x));
  await expect(minimap).toHaveAttribute("data-camera-y", String(near.y));
  // A click on the first row goes to the eastern one.
  await rows.first().click();
  await expect(minimap).toHaveAttribute("data-camera-x", String(east.x));
  await expect(minimap).toHaveAttribute("data-zoom", "0.04");
});

test("only an enemy fighting unit coming into sight is a sighting, not one already there nor a villager", async ({
  page,
}) => {
  test.setTimeout(90_000);
  // Already in sight when the game starts: the baseline, no news.
  const old = { id: 5, x: 8400.5, y: 8300.5, player: 1, kind: 2 };
  // Fog on, all of them on seen ground: who sees the whole map gets no sightings.
  const seen: [number, number, number] = [7_995, 7_995, 510];
  const game = await battle(page, far, [scout, old], [], [], seen);
  await expect(page.locator("#strategic-scene")).toBeVisible();
  const rows = page.locator("#reports-feed li");
  await page.waitForTimeout(6500);
  await expect(rows).toHaveCount(0);

  // An enemy villager is no army.
  game.send({
    units: [{ id: 6, x: 8500.5, y: 8100.5, player: 1, kind: 0 }],
  });
  await page.waitForTimeout(1500);
  await expect(rows).toHaveCount(0);

  // An enemy Militia is.
  game.send({
    units: [{ id: 7, x: 8000.5, y: 8000.5, player: 1, kind: 2 }],
  });
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText("1. Enemy army sighted");
});
