import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test("private effects unlock on click and follow the selected actor", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  const id = "a".repeat(64);
  const sounds = { "select-TownCenter": [id], order: ["b".repeat(64)] };
  await page.route("**/asset-pack/interface.json", (route) =>
    route.fulfill({ json: { sounds } }),
  );
  const requests: string[] = [];
  await page.route("**/asset-pack/sound-*.wav", (route) => {
    requests.push(route.request().url());
    const wave = Buffer.alloc(1644);
    wave.write("RIFF");
    wave.writeUInt32LE(1636, 4);
    wave.write("WAVEfmt ", 8);
    wave.writeUInt32LE(16, 16);
    wave.writeUInt16LE(1, 20);
    wave.writeUInt16LE(1, 22);
    wave.writeUInt32LE(8000, 24);
    wave.writeUInt32LE(16000, 28);
    wave.writeUInt16LE(2, 32);
    wave.writeUInt16LE(16, 34);
    wave.write("data", 36);
    wave.writeUInt32LE(1600, 40);
    return route.fulfill({ contentType: "audio/wav", body: wave });
  });
  await page.addInitScript(() => {
    const start = AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start = function (...args) {
      document.body.dataset["started"] = String(this.buffer?.duration);
      start.apply(this, args);
    };
  });
  expect(
    (await request.post("/maps/reset?scenario=feudal-economy")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=128&y=128&zoom=.8");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#sound-toggle")).toBeEnabled();
  await freshHud(page);
  expect(requests).toHaveLength(0);
  await page.locator("#menu-toggle").click();
  await page.locator("#sound-toggle").click();
  await expect(page.getByRole("slider", { name: "Replies" })).toBeVisible();
  await page.locator("#resume-game").click();
  await page.keyboard.press("Escape");
  await freshHud(page);
  await page.keyboard.press("h");
  await expect(page.locator("body")).toHaveAttribute("data-started", /^0\.1/);
  expect(requests[0]).toContain(id);
  await page.mouse.click(600, 300, { button: "right" });
  await expect.poll(() => requests.length).toBe(2);
});
