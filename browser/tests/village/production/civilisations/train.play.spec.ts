import { expect } from "@playwright/test";
import { test } from "../../../../server.js";
import { playerState, productionFixture } from "../fixture.js";

// The first imported land unit code: it follows the Master of Coin (72).
const inventedUnit = 73;

function nativeCatalog() {
  const name = Buffer.from("Bog Hunter");
  const u16 = (value: number) => [value & 255, value >>> 8];
  const u32 = (value: number) => [...u16(value & 65535), ...u16(value >>> 16)];
  return Buffer.from([
    // Owner civ, seat-to-civ rows, one civ with a single unit.
    ...u16(1),
    ...u16(1),
    ...u16(0),
    ...u16(1),
    ...u16(1),
    ...u16(1),
    ...u16(1),
    ...u16(inventedUnit),
    ...u16(3001),
    name.length,
    ...name,
    2,
    // Combat stats, then a wood/gold cost and one Castle training site.
    ...u16(45),
    ...u16(8),
    ...u16(0),
    ...u16(1),
    ...u32(160),
    ...u32(115),
    1,
    5,
    0,
    7,
    ...u32(18),
    ...u32(0),
    ...u32(20),
    ...u32(35),
    ...u32(0),
    ...u16(1),
    16,
    255,
    255,
    0,
    ...Buffer.alloc(16),
    ...u16(0), // No stat upgrades.
    // No imported buildings, research, or automatic upgrades.
    ...u16(0),
    ...u16(0),
    ...u16(0),
    0, // No age-based research cost factors.
    // One unit recipe, halved by this test's price research.
    ...u16(1),
    0,
    ...u16(inventedUnit),
    ...u16(1),
    12,
    255,
    2,
    ...u32(5000),
    ...u16(0), // No research button places.
  ]);
}

test("trains an imported unit through the Castle command card", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.route("**/asset-pack/civilisations/interface.json", (route) =>
    route.fulfill({
      json: {
        units: {
          3001: {
            page: "review-icon.svg",
            x: 0,
            y: 0,
            width: 32,
            height: 32,
            page_width: 32,
            page_height: 32,
          },
        },
      },
    }),
  );
  await page.route("**/asset-pack/civilisations/review-icon.svg", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="red" /></svg>',
    }),
  );
  await page.route("**/civilisations/match/native/*/*", (route) =>
    route.fulfill({
      contentType: "application/octet-stream",
      body: nativeCatalog(),
    }),
  );
  await page.route("**/civilisations/match/rules/*/*", async (route) => {
    const response = await page.request.get("/pkg/content.json");
    const { rules } = (await response.json()) as { rules: number[] };
    const body = Buffer.alloc(rules.length * 4);
    rules.forEach((word, i) => body.writeInt32LE(word, i * 4));
    await route.fulfill({ contentType: "application/octet-stream", body });
  });
  const buildings = [{ id: 40, kind: 16, x: 8185, y: 8190 }];
  const { commands, update } = await productionFixture(
    page,
    buildings,
    2,
    (1 << 2) | (1 << 14),
  );
  const scene = page.locator("#scene");
  const actor = await scene.evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.id === 40),
  );
  if (!actor) throw new Error("Castle missing from the scene");
  await page.mouse.click(actor.x, actor.y);
  await expect(page.locator("#selection-name")).toHaveText("Castle");
  const train = page.getByRole("button", {
    name: "Train Bog Hunter",
    exact: true,
  });
  await expect(train).toBeEnabled();
  await expect(train).toHaveAttribute("title", /20 wood · 35 gold/);
  update(playerState(2, (1 << 2) | (1 << 14) | (1 << 12)));
  await expect(train).toHaveAttribute("title", /10 wood · 18 gold/);
  await expect(
    train.locator('[data-ui-id="3001"] .original-icon image'),
  ).toHaveAttribute("href", "/asset-pack/civilisations/review-icon.svg");
  await train.click();
  await expect
    .poll(() =>
      commands.some(
        (bytes) =>
          bytes[0] === 5 && bytes[2] === 40 && bytes[3] === inventedUnit,
      ),
    )
    .toBeTruthy();
  await expect(
    page
      .locator("#production-queue")
      .getByRole("button", { name: "Cancel Bog Hunter" }),
  ).toBeVisible();
});
