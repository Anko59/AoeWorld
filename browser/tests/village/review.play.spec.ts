import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { fiveVillagerFixture } from "./fixtures/village.js";
import { workerFixture } from "./fixtures/worker.js";

test("reconnecting preserves an offscreen zero-load gold worker without terrain chunks", async ({
  page,
}) => {
  await gameAssets(page);
  await workerFixture(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  await expect(page.locator("#population")).toHaveText("3/5");
  await expect(page.locator("#workers-gold")).toHaveText("1");
  await page.reload();
  await expect(page.locator("#workers-gold")).toHaveText("1");
  await expect(page.locator("#minimap")).toHaveAttribute("data-map-hash", "");
});

test("Escape disarms Move before the next selection click", async ({
  page,
}) => {
  await gameAssets(page);
  await fiveVillagerFixture(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  await expect(page.locator("#population")).toHaveText("6/10");
  const worker = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        kind: string;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.kind === "Villager"),
  );
  if (!worker) throw new Error("Villager missing");
  await page.mouse.click(worker.x, worker.y);
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "Villager",
  );
  await page.locator("#move-units").click();
  await page.locator("#scene").focus();
  await page.keyboard.press("Escape");
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "0");
  await page.mouse.click(worker.x, worker.y);
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "Villager",
  );
});
