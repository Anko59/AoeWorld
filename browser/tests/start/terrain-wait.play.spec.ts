import { expect } from "@playwright/test";
import { test } from "../../server.js";

// Exercise the real start sequence with a stalled terrain adapter and a live
// match. A virtual clock reproduces the old 90-second deadline without load.
test.beforeEach(async ({ page }) => {
  await page.route("**/start/bootstrap.js", (route) =>
    route.fulfill({
      contentType: "application/javascript",
      body: `
        import { initInterface } from '/interface/hud.js';
        import { initStartSequence } from '/start/sequence.js';
        initInterface();
        window.aoeStart = initStartSequence({
          readJson: async response => response.json(), start() {}, cancel() {},
        });
      `,
    }),
  );
  await page.clock.install();
});

for (const mode of ["new", "resumed", "resumed without a scout"]) {
  const resumed = mode !== "new";
  test(`${mode} live match keeps waiting for terrain past 90 seconds`, async ({
    page,
  }) => {
    if (resumed) {
      await page.addInitScript(() => {
        localStorage.setItem("aoeworld.resume-token", "a".repeat(48));
      });
    }
    await page.goto("/?skipIntro=1");
    if (!resumed) {
      await page
        .getByRole("button", { name: "Single Player", exact: true })
        .click();
    }
    await page.evaluate((resumed) => {
      const start = (
        window as unknown as {
          aoeStart: {
            begin(): void;
            activated(value: unknown): void;
            resume(value: unknown): void;
          };
        }
      ).aoeStart;
      const scene = document.getElementById("scene");
      if (!scene) throw new Error("scene missing");
      scene.dataset["frame"] = "1";
      scene.dataset["viewPainted"] = "false";
      scene.dataset["chunksPending"] = "7";
      scene.dataset["chunksFailed"] = "0";
      const connection = document.getElementById("connection");
      if (!connection) throw new Error("connection UI missing");
      connection.textContent = "connected";
      const minimap = document.getElementById("minimap");
      if (!minimap) throw new Error("minimap missing");
      minimap.dataset["mapHash"] = "b".repeat(64);
      minimap.dataset["raster"] = "ready";
      if (resumed)
        start.resume({ phase: "ready", content_hash: "b".repeat(64) });
      else {
        start.begin();
        start.activated({
          start_available: true,
          content_hash: "b".repeat(64),
        });
      }
    }, resumed);
    await expect(page.locator("#loading-phase")).toContainText(
      "Opening terrain",
    );
    await page.clock.fastForward(91_000);
    await expect(page.locator("#loading-error")).toBeHidden();
    await expect(page.locator("#loading-screen")).toBeVisible();
    await expect(page.locator("#loading-phase")).toHaveText(
      "Opening terrain · 7 chunks remaining",
    );
    await page.locator("#scene").evaluate((scene) => {
      scene.dataset["chunksPending"] = "2";
    });
    await expect(page.locator("#loading-phase")).toHaveText(
      "Opening terrain · 2 chunks remaining",
    );
    await page.evaluate((missingScout) => {
      const scene = document.getElementById("scene");
      if (!scene) throw new Error("scene missing");
      scene.dataset["chunksPending"] = "0";
      scene.dataset["frame"] = "2";
      const minimap = document.getElementById("minimap");
      if (!minimap) throw new Error("minimap missing");
      minimap.dataset["worldWidth"] = minimap.dataset["worldHeight"] = "256";
      minimap.dataset["cameraX"] = minimap.dataset["cameraY"] = "64";
      const primary = document.getElementById("minimap-primary");
      if (!primary) throw new Error("primary missing");
      primary.setAttribute("cx", "64");
      primary.setAttribute("cy", "64");
      primary.setAttribute("visibility", missingScout ? "hidden" : "visible");
      if (missingScout) {
        primary.setAttribute("cx", "0");
        primary.setAttribute("cy", "0");
        document.getElementById("recenter")?.addEventListener("click", () => {
          minimap.dataset["cameraX"] = "0";
        });
      }
    }, mode === "resumed without a scout");
    await page.clock.fastForward(1000);
    await expect(page.locator("#loading-screen")).toBeVisible();
    await page.locator("#scene").evaluate((scene) => {
      scene.dataset["viewPainted"] = "true";
    });
    if (mode === "resumed without a scout") {
      // Before the first snapshot focuses the town the marker is hidden too:
      // the loading screen keeps waiting until the client reports the focus.
      await page.clock.fastForward(1000);
      await expect(page.locator("#loading-screen")).toBeVisible();
      await page.locator("#scene").evaluate((scene) => {
        scene.dataset["townFocused"] = "true";
      });
    }
    await page.clock.fastForward(1000);
    await expect(page.locator("#start-sequence")).toBeHidden();
    const map = page.locator("#minimap");
    await expect(map).toHaveAttribute("data-camera-x", "64");
    await expect(page.locator("body")).toHaveAttribute(
      "data-start-state",
      "game",
    );
  });
}
