import { expect } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";

test("places an allied flare on the minimap without moving the camera", async ({
  page,
  request,
}) => {
  test.setTimeout(95_000);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await page.locator("#unpause-game").click();

  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await page
    .getByRole("combobox", { name: "Request", exact: true })
    .selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  const log = page.getByRole("list", { name: "Message log" });
  await expect(log).toContainText(
    "Lyon → You: Accepted · Agree to an alliance",
  );
  await expect(
    page.getByRole("combobox", { name: "Stance toward Lyon" }),
  ).toHaveValue("2");
  await page.getByRole("button", { name: "Send tribute to Lyon" }).click();
  await expect(log).toContainText("You → Lyon: Sent 100 food in tribute.");
  await page.getByRole("button", { name: "Close diplomacy" }).click();

  const signal = page.getByRole("button", { name: "Signal allies" });
  await signal.click();
  await expect(signal).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(signal).toHaveAttribute("aria-pressed", "false");

  const minimap = page.locator("#minimap");
  const cameraX = await minimap.getAttribute("data-camera-x");
  const cameraY = await minimap.getAttribute("data-camera-y");
  await signal.click();
  const map = page.locator("#minimap-map");
  const bounds = await map.boundingBox();
  if (!bounds) throw new Error("The minimap is missing");
  await map.click({ position: { x: bounds.width / 2, y: bounds.height / 2 } });
  await expect(minimap.locator("[data-allied-flare]")).toBeVisible();
  await expect(signal).toHaveAttribute("aria-pressed", "false");
  await expect(minimap).toHaveAttribute("data-camera-x", cameraX ?? "");
  await expect(minimap).toHaveAttribute("data-camera-y", cameraY ?? "");
  await expect(minimap.locator("[data-allied-flare]")).toHaveCount(0, {
    timeout: 8000,
  });
});
