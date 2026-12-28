import { expect } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("first meeting opens diplomacy while scores stay public", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1280, height: 720 });
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=first-meeting")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=107&y=104&zoom=.75");
  const open = page.getByRole("button", { name: "Diplomacy", exact: true });
  const unknown = page.locator("#diplomacy-unknown");
  const rows = page.locator("#diplomacy-rows");
  const whisper = page.locator('#match-chat-audience option[value="1"]');
  await open.click();
  await expect(unknown).toHaveText("1 realm still unknown");
  await expect(rows.locator("tr")).toHaveCount(0);
  await expect(whisper).toHaveCount(0);
  await expect(page.locator("#diplomacy-request")).toBeHidden();
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await page.getByText("Scoreboard", { exact: true }).click();
  await expect(page.locator("#scoreboard-players")).toContainText("Lyon");
  await page.getByText("Scoreboard", { exact: true }).click();
  await page.locator("#unpause-game").click();
  const notice = page.locator("#diplomacy-meeting");
  await expect(notice).toBeVisible({ timeout: 45_000 });
  await expect(notice).toHaveText("You have met Lyon");
  await open.click();
  await expect(unknown).toHaveText("0 realms still unknown");
  await expect(rows).toContainText("Lyon");
  await expect(whisper).toHaveText("Lyon");
  await expect(page.locator("#diplomacy-recipient")).toContainText("Lyon");
});
