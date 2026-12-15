import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { fiveVillagerFixture } from "../fixtures/village.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";
import { gameAssets } from "../../game-assets.js";
import { darkAgeState } from "../../wire/buildings.js";
import { building, uint } from "../input/fixture.js";

for (const available of [false, true]) {
  test(`original UI catalog ${available ? "hydrates original art" : "keeps SVG fallback"}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await gameAssets(page, true);
    // Synthetic metadata and pixels only: no original images in this test.
    const art = {
      page: "ui-test.svg",
      x: 0,
      y: 0,
      width: 36,
      height: 36,
      page_width: 36,
      page_height: 36,
    };
    const deArt = { ...art, page: "ui-de.svg" };
    // Native menu panels are large crops; the frame module cuts them to their bounds.
    const dePanel = (role: string, width: number, height: number) => ({
      ...art,
      page: `ui-de-${role}.svg`,
      width,
      height,
      page_width: width,
      page_height: height,
    });
    await page.route("**/asset-pack/**", (route) => {
      if (route.request().url().endsWith("interface.json") && !available) {
        return route.fulfill({ status: 404, body: "No local UI catalog" });
      }
      if (route.request().url().endsWith("interface.json") && available) {
        if (route.request().url().endsWith("buildings/interface.json")) {
          const themeArt = { ...art, page: "ui-de-theme.svg" };
          return route.fulfill({
            json: {
              families: { Britons: "WEST" },
              units: { 109: deArt },
              technologies: { 22: deArt, 103: deArt },
              commands: { stop: deArt, build: deArt },
              resources: { wood: deArt },
              panels: {
                "western-commands": dePanel("commands", 660, 413),
                "western-selection": dePanel("selection", 1368, 413),
                "western-minimap": dePanel("minimap", 860, 413),
                "western-top": deArt,
                portrait: deArt,
                button: deArt,
                "WEST-topbar": themeArt,
                "WEST-resource-panel": themeArt,
                "WEST-menu-panel": themeArt,
                "WEST-parchment": themeArt,
                "WEST-stone": themeArt,
                "WEST-table": themeArt,
                "WEST-shield-dark": themeArt,
                "WEST-shield-dark-hover": themeArt,
                "banner-blue": themeArt,
                "menu-background": {
                  ...deArt,
                  page: "ui-de-menu.svg",
                  x: 36,
                  width: 800,
                  height: 800,
                  page_width: 836,
                  page_height: 800,
                },
              },
            },
          });
        }
        return route.fulfill({
          json: {
            units: { 83: art, 109: art },
            technologies: { 22: art, 101: art },
            commands: { move: art, stop: art, build: art, military: art },
            resources: { wood: art },
            panels: {
              "western-commands": art,
              "western-selection": art,
              "western-minimap": art,
              "western-top": art,
              button: art,
            },
          },
        });
      }
      if (route.request().url().endsWith("ui-test.svg")) {
        return route.fulfill({
          contentType: "image/svg+xml",
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36"><rect width="36" height="36" fill="#abc"/></svg>',
        });
      }
      if (route.request().url().endsWith("ui-de-theme.svg")) {
        return route.fulfill({
          contentType: "image/svg+xml",
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36"><rect width="36" height="36" fill="#214"/></svg>',
        });
      }
      if (route.request().url().endsWith("ui-de.svg")) {
        return route.fulfill({
          contentType: "image/svg+xml",
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36"><rect width="36" height="36" fill="#d43"/></svg>',
        });
      }
      const panelPage = /ui-de-(commands|selection|minimap)\.svg$/.exec(
        route.request().url(),
      );
      if (panelPage) {
        const [w, h] = (
          {
            commands: [660, 413],
            selection: [1368, 413],
            minimap: [860, 413],
          } as const
        )[panelPage[1] as "commands"];
        return route.fulfill({
          contentType: "image/svg+xml",
          body: `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect x="0" y="34" width="${w - 100}" height="${h - 34}" fill="#d43"/></svg>`,
        });
      }
      if (route.request().url().endsWith("ui-de-menu.svg")) {
        return route.fulfill({
          contentType: "image/svg+xml",
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="836" height="800"><defs><filter id="noise"><feTurbulence type="fractalNoise" baseFrequency=".95" numOctaves="3" seed="1"/></filter></defs><rect width="36" height="800" fill="#0f0"/><rect x="36" width="800" height="800" filter="url(#noise)"/><rect x="36" width="1" height="1" fill="#d43"/></svg>',
        });
      }
      return route.fallback();
    });
    let ageState = darkAgeState;
    await fiveVillagerFixture(
      page,
      undefined,
      undefined,
      () => ageState,
      false,
      2,
      5,
      [
        building(20, 2, 8204, 8204, 2),
        building(21, 4, 8206, 8204, 2),
        building(22, 17, 8208, 8204, 3),
        building(23, 18, 8211, 8204, 4),
      ],
    );
    await page.goto("/?play=1");
    await expect(page.locator("#connection")).toHaveText("connected");
    await centerVillage(page, true);
    await expect(page.locator("#selection-name")).toHaveText("Town Center");
    await expect(page.locator("#train-villager")).toBeEnabled();
    await expect(page.locator("#research-loom")).toBeVisible();
    if (available) {
      await expect(page.locator("html")).toHaveAttribute(
        "data-interface-art",
        "original",
      );
      // Theme panels and families arrive only via the buildings overlay.
      await expect(page.locator("html")).toHaveAttribute(
        "data-theme-art",
        "original",
      );
      await expect(page.locator("html")).toHaveCSS("--ui-topbar", /blob:/);
      await expect(page.locator("html")).toHaveCSS("--ui-frame-stone", /blob:/);
      await expect(
        page.locator('#selection-portrait [data-ui-id="109"] .original-icon'),
      ).toBeVisible();
      await expect(
        page.locator('#research-loom [data-ui-id="22"] .original-icon'),
      ).toBeVisible();
      await expect(
        page.locator("#research-loom .original-icon image"),
      ).toHaveAttribute("href", "/asset-pack/buildings/ui-de.svg");
      await expect(
        page.locator('#top-bar [data-ui-id="wood"] .original-icon'),
      ).toBeVisible();
      await expect(
        page.locator('#top-bar [data-ui-id="wood"] .original-icon image'),
      ).toHaveAttribute("href", "/asset-pack/buildings/ui-de.svg");
      const panel = /\/asset-pack\/buildings\/ui-de\.svg/;
      await expect(page.locator("#selection-portrait")).toHaveCSS(
        "background-image",
        panel,
      );
      // The family frame covers the catalog's inline top bar with three layers.
      const bar = await page.locator("#top-bar").evaluate((node) => {
        const style = getComputedStyle(node);
        const layers = ["resource-panel", "menu-panel", "topbar"].map((role) =>
          style.getPropertyValue(`--ui-${role}`).trim(),
        );
        // Let the browser serialize URL quotes just as it does for the frame.
        const expected = document.createElement("div").style;
        expected.backgroundImage = layers.join(", ");
        return {
          inline: node.style.backgroundImage,
          frame: getComputedStyle(node, "::before").backgroundImage,
          expected: expected.backgroundImage,
        };
      });
      expect(bar.inline).toMatch(panel);
      expect(bar.expected.match(/blob:/g)).toHaveLength(3);
      expect(bar.frame).toBe(bar.expected);
      for (const role of ["commands", "selection", "minimap"]) {
        await expect(page.locator(`#${role}>.frame-art`).first()).toHaveCSS(
          "background-image",
          new RegExp(`/asset-pack/buildings/ui-de-${role}\\.svg|blob:`),
        );
      }
      await expect(page.locator("#research-loom")).toHaveCSS(
        "background-image",
        /blob:/,
      );
      await expect(page.locator("html")).toHaveCSS(
        "--ui-menu-image",
        /^url\(["']?(?:blob:|data:image\/png;base64,)/,
      );
      const pixels = await page.evaluate(async () => {
        const style = getComputedStyle(document.documentElement);
        return Promise.all(
          ["--ui-button-image", "--ui-menu-image"].map(async (name) => {
            const value = style.getPropertyValue(name).trim();
            const image = new Image();
            image.src = value
              .replace(/^url\(["']?/, "")
              .replace(/["']?\)$/, "");
            await image.decode();
            const canvas = document.createElement("canvas");
            canvas.width = canvas.height = 1;
            const context = canvas.getContext("2d");
            if (!context) throw new Error("No interface crop canvas");
            context.drawImage(image, 0, 0);
            return Array.from(context.getImageData(0, 0, 1, 1).data);
          }),
        );
      });
      expect(pixels).toEqual([
        [221, 68, 51, 255],
        [221, 68, 51, 255],
      ]);
      await expect(page.locator("#research-feudal-age")).toBeDisabled();
      await expect(page.locator("#research-feudal-age")).toHaveCSS(
        "filter",
        "none",
      );
      await page.screenshot({ path: "../.cache/showcase/command-colours.png" });
      // The Castle Age snapshot exposes Imperial as the next advancement.
      ageState = [2, ...uint((1 << 2) | (1 << 14))];
      await page.reload();
      await expect(page.locator("#connection")).toHaveText("connected");
      await centerVillage(page, true);
      await expect(
        page.locator("#research-imperial-age .original-icon image"),
      ).toHaveAttribute("href", "/asset-pack/buildings/ui-de.svg");
    } else {
      await expect(page.locator("html")).toHaveAttribute(
        "data-interface-art",
        "fallback",
      );
      await expect(
        page.locator("#selection-portrait .fallback-icon"),
      ).toBeVisible();
    }
    const worker = await page.locator("#scene").evaluate((el) =>
      (
        JSON.parse(el.getAttribute("data-actors") ?? "[]") as {
          kind: string;
          x: number;
          y: number;
        }[]
      ).find((a) => a.kind === "Villager"),
    );
    if (!worker) throw new Error("Worker missing");
    await page.mouse.dblclick(worker.x, worker.y);
    await expect(page.locator("#selected-icons .unit-token")).toHaveCount(5);
    if (available) {
      await expect(page.locator("#selected-icons .original-icon")).toHaveCount(
        5,
      );
      await expect(
        page.locator("#stop-units .original-icon image"),
      ).toHaveAttribute("href", "/asset-pack/buildings/ui-de.svg");
      const token = await page
        .locator("#selected-icons .unit-token")
        .first()
        .elementHandle();
      // An unchanged selection must retain its DOM across authoritative refreshes.
      await expect
        .poll(() => page.locator("#scene").getAttribute("data-hud-revision"))
        .not.toBe("0");
      await page.waitForTimeout(600);
      expect(await token?.evaluate((el) => el.isConnected)).toBe(true);
    }
    await page.keyboard.press("q");
    await expect(page.locator("#build-house")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("#build-house")).toBeHidden();
    // Exercise the presentation boundary with the same bounded numeric fields
    // Rust emits for a Barracks. A queue must never inherit Villager art.
    await page.evaluate(async () => {
      const catalogPath = "/interface/menu/catalog.js";
      const { buildingKinds, techKinds, trainingKinds } = await import(
        catalogPath
      );
      const buildings = Reflect.get(window, "aoeBuildings") as {
        selection(state: {
          selected: {
            id: number;
            kind: string;
            player: number;
            owned: boolean;
            hp: number;
            maxHp: number;
          }[];
          queue: {
            id: number;
            elapsed: number;
            total: number;
            entries: number[][];
          };
          trainingRows: [];
        }): void;
        update(values: Float64Array): void;
      };
      const update = buildings.update;
      buildings.update = () => {};
      const hud = Reflect.get(window, "aoeInterface") as {
        numeric(values: Float64Array, status: string): void;
      };
      hud.numeric = () => {};
      const values = new Float64Array(
        32 + techKinds.length + buildingKinds.length + trainingKinds.length,
      );
      values.set([0, buildingKinds.indexOf("Barracks"), 1000, 1000, 1000, -1]);
      const militia = trainingKinds.indexOf("Militia");
      buildings.selection({
        selected: [
          {
            id: 1,
            kind: "Barracks",
            player: 0,
            owned: true,
            hp: 1000,
            maxHp: 1000,
          },
        ],
        queue: {
          id: 1,
          elapsed: 5,
          total: 10,
          entries: [
            [1, 0, militia],
            [2, 0, militia],
          ],
        },
        trainingRows: [],
      });
      update(values);
    });
    await expect(page.locator("#production-label")).toHaveText(
      "Training Militia · 50%",
    );
    await expect(
      page.locator('#production-queue [data-ui-id="74"]'),
    ).toHaveCount(2);
    await expect(
      page.locator('#production-queue [data-ui-id="83"]'),
    ).toHaveCount(0);
  });
}

test("mixed Archery Range queue keeps each authoritative unit icon", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  await centerVillage(page);
  await page.mouse.move(640, 360);
  await page.mouse.wheel(0, 288);
  await freshHud(page);
  const range = await page.locator("#scene").evaluate((el) =>
    (
      JSON.parse(el.getAttribute("data-actors") ?? "[]") as {
        kind: string;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.kind === "ArcheryRange"),
  );
  if (!range) throw new Error("Archery Range missing");
  // Native roofs can overlap another building's ground hotspot. Select the
  // Range's unobstructed roof while preserving the queue/icon assertions.
  for (const dy of [0, -24, -48, -72, -96]) {
    await page.mouse.click(range.x, range.y + dy);
    await freshHud(page);
    if (
      (await page.locator("#selection").getAttribute("data-kind")) ===
      "ArcheryRange"
    )
      break;
  }
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "ArcheryRange",
  );
  await page.locator("#train-archer").click();
  await page.locator("#train-skirmisher").click();
  await expect(page.locator("#production-queue .unit-token")).toHaveCount(2);
  await expect(page.locator('#production-queue [data-ui-id="4"]')).toHaveCount(
    1,
  );
  await expect(page.locator('#production-queue [data-ui-id="7"]')).toHaveCount(
    1,
  );
});
