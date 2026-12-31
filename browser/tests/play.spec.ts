import { test } from "../server.js";
import { expect, type Page } from "@playwright/test";
import { PNG } from "pngjs";
import { administer } from "./admin.js";
import { gameAssets } from "./game-assets.js";
import { openTab } from "./rendering/fixtures/cockpit-tabs.js";
import { completedJob, setup } from "./start/skirmish.js";
import { saveMatch } from "./start/saves/flow.js";
import { actors, select } from "./village/fixtures/actors.js";
import { menuFrames } from "./village/fixtures/menu-frames.js";
import { sentByRightClick } from "./village/fixtures/orders-sent.js";
import { centerVillage, freshHud } from "./village/fixtures/resources.js";
import { readable } from "./village/fixtures/text-boxes.js";

test.beforeEach(async ({ page }) => {
  await gameAssets(page, true);
});

async function painted(page: Page) {
  // Read the compositor output in the middle of the map, away from the HUD.
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-view-painted", "true");
  await expect(scene).toHaveAttribute("data-chunks-failed", "0");
  await expect
    .poll(async () => {
      // Stop submitting game frames while Chromium copies the displayed one.
      // The Playwright locator runs in its own world and still checks visibility.
      const resume = await page.evaluateHandle(() => {
        const frame = window.requestAnimationFrame;
        let release: () => void;
        const held = new Promise<void>((done) => {
          release = done;
        });
        window.requestAnimationFrame = (draw) =>
          frame.call(window, () => {
            void held.then(() => requestAnimationFrame(draw));
          });
        return () => {
          window.requestAnimationFrame = frame;
          release();
        };
      });
      const pixels = await scene.screenshot().finally(async () => {
        await resume.evaluate((release) => release());
        await resume.dispose();
      });
      const { data, width, height } = PNG.sync.read(pixels);
      const colors = new Set<number>();
      for (let y = Math.floor(height / 3); y < height / 2; y += 3)
        for (let x = Math.floor(width / 3); x < (2 * width) / 3; x += 3)
          colors.add(data.readUInt32BE(4 * (y * width + x)));
      return colors.size;
    })
    .toBeGreaterThan(8);
}

/** A watcher has no realm: none is marked, tinted or addressed as theirs. */
async function watchedAlike(page: Page) {
  const state = (await (await page.request.get("/spectate")).json()) as {
    players: { town_centers: { x: number; y: number }[] }[];
  };
  const town = state.players.flatMap((player) => player.town_centers)[0];
  if (!town) throw new Error("No town to watch");
  const look = (zoom: string) =>
    page.evaluate((hash) => {
      location.hash = hash;
    }, `x=${town.x}&y=${town.y}&zoom=${zoom}`);
  // The first seat's row is shown first, in its own blue. A watcher's chosen
  // colour (blue by default) swaps with nobody's.
  await expect(
    page.locator('#spectator tr[data-shown="true"]'),
  ).toHaveAttribute("style", /rgb\(65,\s*145,\s*245\)/);
  await expect(page.locator("#kingdom-activity")).toBeHidden();
  await look(".04");
  const far = page.locator("#strategic-scene");
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await expect(far).toHaveAttribute("data-province-fills", /[1-9]/);
  await page.screenshot({ path: "../reports/e2e/watched-far.png" });
  // No province is tinted as anybody's own.
  await expect(far).toHaveAttribute("data-province-own", "0");
  // A drag is not a click: it does not zoom in where it ends.
  await page.mouse.move(600, 300);
  await page.mouse.down();
  await page.mouse.move(720, 380, { steps: 4 });
  await page.mouse.up();
  const before = Number(await far.getAttribute("data-redraws"));
  await expect
    .poll(async () => Number(await far.getAttribute("data-redraws")))
    .toBeGreaterThan(before);
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  const places = page.locator("#strategic-settlements .settlement-label");
  await expect(places).not.toHaveCount(0);
  await expect(places.and(page.locator('[data-owned="true"]'))).toHaveCount(0);
  await expect(page.locator("#top-bar .stockpiles")).toBeHidden();
  await expect(page.locator("#alert-bell")).toBeHidden();
  await page.locator("#scoreboard").evaluate((board: HTMLDetailsElement) => {
    board.hidden = false;
    board.open = true;
  });
  const scores = page.locator("#scoreboard-players tr");
  await expect(scores).not.toHaveCount(0);
  await expect(page.locator("#scoreboard-players")).not.toContainText(/you/i);
  await expect(page.locator("#strategic-map-key")).not.toContainText(
    /your|no governor/i,
  );
  await page.locator("#scoreboard").evaluate((board: HTMLDetailsElement) => {
    board.open = false;
  });
  await expect(page.locator("#strategic-cockpit")).toBeHidden();
  // Nor in the view of one player alone.
  await page.locator("#spectator .spectator-name").first().click();
  await expect(page.locator("#see-everything")).toHaveAttribute(
    "aria-pressed",
    "false",
  );
  const drawn = Number(await far.getAttribute("data-redraws"));
  await expect
    .poll(async () => Number(await far.getAttribute("data-redraws")))
    .toBeGreaterThan(drawn);
  await expect(far).toHaveAttribute("data-province-own", "0");
  await expect(places.and(page.locator('[data-owned="true"]'))).toHaveCount(0);
  await page.locator("#see-everything").click();
  await expect(page.locator("#see-everything")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await look("1");
  await expect.poll(async () => (await actors(page)).length).toBeGreaterThan(0);
  expect((await actors(page)).filter((actor) => actor.owned)).toEqual([]);
  await watcherOrdersNothing(page);
  await watcherHearsNoDefeat(page);
}

/** A villager of the viewed seat can be selected, but not sent anywhere. */
async function watcherOrdersNothing(page: Page) {
  // The orders of this one seat are the only ones the client would still send.
  const viewed = Number(
    await page.locator("#spectator").getAttribute("data-player"),
  );
  const state = (await (await page.request.get("/spectate")).json()) as {
    players: { id: number; town_centers: { x: number; y: number }[] }[];
  };
  const town = state.players.find((p) => p.id === viewed)?.town_centers[0];
  if (!town) throw new Error("The viewed seat has no town");
  await page.evaluate((hash) => {
    location.hash = hash;
  }, `x=${town.x}&y=${town.y}&zoom=1`);
  // The watcher's panel lies over the top of the view, where the seat's
  // villagers may work: put it aside so the pointer reaches them.
  const panel = page.locator("#spectator");
  await panel.evaluate((element: HTMLElement) => {
    element.hidden = true;
  });
  // Only a villager the pointer reaches, with room for the order beside it.
  const villagers = async () =>
    page.evaluate(
      (found) =>
        found.filter(({ x, y }) => {
          const reached = (px: number, py: number) =>
            document.elementFromPoint(px, py)?.id === "scene";
          return reached(x, y) && reached(x + 90, y + 60);
        }),
      (await actors(page)).filter(
        (a) => a.kind === "Villager" && a.player === viewed,
      ),
    );
  await expect.poll(async () => (await villagers()).length).toBeGreaterThan(0);
  // They walk: take the next one until a click holds.
  let attempt = 0;
  let at = { x: 0, y: 0 };
  await expect(async () => {
    const found = await villagers();
    const next = found[attempt++ % found.length];
    if (!next) throw new Error("No villager in view");
    at = next;
    await page.mouse.click(at.x, at.y);
    await freshHud(page);
    expect((await actors(page)).filter((a) => a.selected)).not.toEqual([]);
  }).toPass({ timeout: 20_000 });
  const selected = (await actors(page)).filter((a) => a.selected);
  expect(selected.map((a) => a.player)).toEqual([viewed]);
  const click = await sentByRightClick(page, at.x + 90, at.y + 60);
  expect(click).toMatchObject({ presses: 1, frames: 0 });
  await panel.evaluate((element: HTMLElement) => {
    element.hidden = false;
  });
}

/** Another realm's relic victory is nobody's defeat. */
async function watcherHearsNoDefeat(page: Page) {
  const heard = await page.evaluate(() => {
    const relics = (
      window as unknown as {
        aoeRelics: { update(info: number[], marks: number[]): void };
      }
    ).aoeRelics;
    relics.update([0, -1, -1, 0, 65535, 0, 0, 0, 0], []);
    relics.update([0, -1, 1, 0, 65535, 0, 0, 1, 0], []);
    return (window as unknown as { heard: string[] }).heard;
  });
  await expect(page.locator("#relic-victory")).toContainText(
    "won a relic victory",
  );
  expect(heard.filter((key) => /victory|defeat/.test(key))).toEqual([]);
}

/** Replaces the sound mixer, which is silent without the private pack. */
async function listen(page: Page) {
  await page.route("**/interface/sound/mixer.js", (route) =>
    route.fulfill({
      contentType: "text/javascript",
      body: `window.heard = [];
export const installSounds = () => {};
export const cue = async (bus, keys) => { window.heard.push(...keys); };
export const choose = () => undefined;
export const active = () => false;
export const answers = () => false;
export const usage = () => ({ bytes: 0, clips: 0, voices: 0 });`,
    }),
  );
}

test("start a game, save it and return as player, spectator and admin", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("Missing prepared landscape");
  await completedJob(page, hash);
  const { population, saved, id } =
    await test.step("start from Single Player and save the running game", async () => {
      await setup(page);
      return saveMatch(page);
    });
  await test.step("load the stored game from the main menu", async () => {
    await page.getByRole("button", { name: "Load Game" }).click();
    await page
      .locator(`#saves-list li[data-save="${id}"]`)
      .getByRole("button", { name: "Resume E2E save" })
      .click();
    await expect(page.locator("#start-sequence")).toBeHidden({
      timeout: 60_000,
    });
    await expect(page.locator("#connection")).toHaveText("connected");
    await expect(page.locator("#minimap")).toHaveAttribute(
      "data-map-hash",
      hash,
    );
    await expect(page.locator("#population")).toHaveText(population);
    await expect
      .poll(
        async () => (await page.locator("#game-clock").innerText()) >= saved,
      )
      .toBe(true);
    await painted(page);
  });
  await test.step("picture the player's own far view", async () => {
    await page.evaluate(() => {
      location.hash = "x=128&y=128&zoom=.04";
    });
    await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
    await expect(page.locator("#strategic-scene")).toHaveAttribute(
      "data-province-fills",
      /[1-9]/,
    );
    // Its player sees a province of their own, a watcher none.
    await expect(page.locator("#strategic-scene")).toHaveAttribute(
      "data-province-own",
      /[1-9]/,
    );
    await page.screenshot({ path: "../reports/e2e/own-far.png" });
  });
  await test.step("watch the running match without fog", async () => {
    await listen(page);
    await administer(page);
    await page.goto("/?skipIntro=1&menu=1");
    await page.getByRole("button", { name: "Watch Game" }).click();
    await expect(page.locator("#spectator tbody tr")).not.toHaveCount(0);
    await expect(page.locator("#see-everything")).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });
  await test.step("no watched realm is the watcher's own", () =>
    watchedAlike(page));
  await test.step("read the live admin dashboard", async () => {
    await page.goto("/admin/");
    await expect(
      page.getByRole("heading", { name: "The Overseer" }),
    ).toBeVisible();
    await expect(page.locator(".figure").first()).toContainText(/realm/);
  });
});

test("defend and expand a Feudal village", async ({ page, request }) => {
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await menuFrames(page, "definitive");
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await centerVillage(page);
  await page.mouse.move(640, 360);
  await page.mouse.wheel(0, 288);
  await freshHud(page);
  const scene = page.locator("#scene");
  // The HUD can publish zoomed coordinates before the frame used for picking.
  await expect(scene).toHaveAttribute("data-view-painted", "true");
  const unit = async (kind: string) =>
    (await actors(page)).find((a) => a.owned && a.kind === kind);
  await expect
    .poll(async () =>
      (await actors(page)).some((a) => !a.owned && a.kind === "Militia"),
    )
    .toBe(true);
  const militia = (await actors(page)).find(
    (a) => !a.owned && a.kind === "Militia",
  );
  if (!militia) throw new Error("Missing raider");
  await Promise.all([
    test.step("see the raider take damage", async () => {
      await expect
        .poll(
          async () => (await actors(page)).find((a) => a.id === militia.id)?.hp,
          { timeout: 40_000 },
        )
        .toBeLessThan(militia.maxHp);
    }),
    test.step("select production buildings and order defenders", async () => {
      await select(page, "ArcheryRange");
      await expect(page.locator("#selection")).toHaveAttribute(
        "data-kind",
        "ArcheryRange",
      );
      await page.locator("#train-archer").click();
      await select(page, "Barracks");
      await page.locator("#train-spearman").click();
      await select(page, "Blacksmith");
      await page.locator("#research-fletching").click();
      await expect.poll(() => unit("Archer")).toBeDefined();
      await expect.poll(() => unit("Spearman")).toBeDefined();
    }),
  ]);
  await test.step("check Fletching on the trained archer", async () => {
    await select(page, "Archer");
    await expect(page.locator("#unit-combat")).toContainText("Attack 5");
    await expect(page.locator("#unit-combat")).toContainText("Range 5");
  });
  await test.step("read a Barracks and its full queue", async () => {
    await select(page, "Barracks");
    const spearman = page.locator("#train-spearman");
    for (let n = 0; n < 15; n += 1) await spearman.click();
    const queue = page.locator("#production-queue > *");
    await expect.poll(() => queue.count()).toBeGreaterThan(9);
    await readable(page);
    await page.setViewportSize({ width: 1280, height: 720 });
  });
  await test.step("zoom out and commission a house", async () => {
    await page.evaluate(() => {
      location.hash = "x=128&y=128&zoom=.04";
    });
    await expect(scene).toHaveAttribute("data-lod", "markers");
    await openTab(page, "build");
    const population = page.locator("#population");
    const cap = Number((await population.innerText()).split("/")[1]);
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
    await expect(population).toHaveText(new RegExp(`/${cap + 5}$`), {
      timeout: 35_000,
    });
  });
  await test.step("save a war camp and return to unit view", async () => {
    await page.getByRole("button", { name: "Edit war camp" }).click();
    const editor = page.locator("#camp-editor");
    await expect(editor.locator("canvas")).toHaveAttribute(
      "data-whole",
      "true",
    );
    await editor.locator("input").fill("Front");
    await editor.getByRole("button", { name: "Save", exact: true }).click();
    await expect(editor.locator(".camp-status")).toContainText("Saved as");
    await editor.getByRole("button", { name: "Save and place" }).click();
    await expect(scene).toHaveAttribute("data-camp", "armed");
    await page.keyboard.press("Escape");
    await page.evaluate(() => {
      location.hash = "x=128&y=128&zoom=1";
    });
    await expect(scene).toHaveAttribute("data-lod", "sprites");
    await painted(page);
  });
});

test("train, move and seat a Steward in a Castle Age town", async ({
  page,
  request,
}) => {
  expect(
    (await request.post("/maps/reset?scenario=steward-economy")).status(),
  ).toBe(204);
  await menuFrames(page, "definitive");
  await page.goto("/?play=1#x=141&y=136&zoom=.5");
  await expect(page.locator("#connection")).toHaveText("connected");
  const menu = page.locator("#bottom-panel");
  await expect(menu).toHaveAttribute("data-frame", "native");
  await freshHud(page);
  await select(page, "TownCenter");
  await page.locator("#train-steward").click();
  const steward = async () =>
    (await actors(page)).find((a) => a.kind === "Steward");
  // A new Steward goes into its Town Center by itself. Order it out.
  await expect(
    page.locator('#garrison-units [aria-label^="Ungarrison Steward"]'),
  ).toBeAttached({ timeout: 35_000 });
  await page.keyboard.press("g");
  await expect.poll(steward).toBeDefined();
  await select(page, "Steward");
  await expect(page.locator("#steward-status")).toContainText(
    "any owned Town Center",
  );
  await page.mouse.click(640, 480, { button: "right" });
  await expect.poll(async () => (await steward())?.y ?? 0).toBeGreaterThan(430);
  await expect(page.locator("#selection-task")).toHaveText("Idle");
  await page.locator("#garrison").click();
  const town = (await actors(page)).find(
    (a) => a.owned && a.kind === "TownCenter",
  );
  if (!town) throw new Error("Missing Town Center");
  await page.mouse.click(town.x, town.y, { button: "right" });
  // Follow the receiving town immediately. Once inside, the Steward is hidden
  // and a combat record lookup for the old selection would be refused.
  await page.mouse.click(town.x, town.y);
  await expect.poll(steward, { timeout: 20_000 }).toBeUndefined();
  await expect(page.locator("#manager-card .mc-chain")).toContainText(
    "Steward",
  );
  // The seated Town Center's panel: no two texts overlap, none is cut.
  await expect(page.locator("#manager-card")).toBeVisible();
  await readable(page);
  // Details adds the queue and scrolls, so a line may stand half in view.
  await page.locator("#selection-tabs [data-view=details]").click();
  await page.locator("#train-villager").click();
  await expect(page.locator("#production-timeline .tl-run")).toBeVisible();
  await readable(page, true);
  // A late size notice of the browser is no crash of the game.
  await page.evaluate(() => {
    const message = "ResizeObserver loop completed.";
    window.dispatchEvent(new ErrorEvent("error", { message }));
  });
  await expect(page.locator("#connection")).toHaveText("connected");
});

test("turn an enemy into an ally through diplomacy", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset?scenario=diplomacy")).status()).toBe(
    204,
  );
  // The trial's menu frames are too low for the menu: the drawn one stays.
  await menuFrames(page, "trial");
  await page.goto("/?play=1#x=201&y=201&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  const menu = page.locator("#bottom-panel");
  await expect(menu).toHaveAttribute("data-frame", "none");
  await page.locator("#unpause-game").click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const row = page
    .locator("#diplomacy-rows")
    .getByRole("row", { name: /Lyon/ });
  const theirs = row.getByRole("cell").first();
  await expect(theirs).toHaveText("Enemy");
  await page
    .getByRole("combobox", { name: "Request", exact: true })
    .selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(theirs).toHaveText("Ally");
  await expect(
    row.getByRole("combobox", { name: "Stance toward Lyon" }),
  ).toHaveValue("2");
});
