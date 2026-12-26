import { expect, type Page } from "@playwright/test";
import { mkdir, readFile } from "node:fs/promises";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { foodBeforeScoutUpkeep, scoutUpkeep } from "../fixtures/food.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";
import { forceCanvas, forceWebGl } from "../../rendering/backends.js";

test.use({ video: "on" });

type Actor = {
  id: number;
  kind: string;
  x: number;
  y: number;
  owned: boolean;
  selected: boolean;
  hp: number;
  task: string;
};
const actors = async (page: Page): Promise<Actor[]> =>
  JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  );
async function select(
  page: Page,
  kind: string,
  match: (actor: Actor) => boolean = () => true,
) {
  let attempt = 0;
  await expect(async () => {
    await freshHud(page);
    const candidates = (await actors(page)).filter(
      (a) =>
        a.kind === (kind === "Town Center" ? "TownCenter" : kind) &&
        match(a),
    );
    const actor = candidates[attempt++ % candidates.length];
    if (!actor) throw new Error(`${kind} has no target`);
    await page.mouse.click(actor.x, actor.y - (kind === "Villager" ? 8 : 0));
    // Same-kind selections leave the label unchanged. Wait for the actor
    // snapshot produced after this click before saving a control group.
    await freshHud(page);
    await expect(page.locator("#selection-name")).toHaveText(kind, {
      timeout: 500,
    });
    expect(
      (await actors(page)).filter((a) => a.selected).map((a) => a.id),
    ).toEqual([actor.id]);
  }).toPass({ timeout: 20_000, intervals: [500] });
}

// A seated Steward's Overview is his board (#2009); the Town Center's own panel
// and the sliders are under Details.
const tab = (page: Page, name: "Overview" | "Details") =>
  page.getByRole("tab", { name, exact: true }).click();

async function centerTownCenter(page: Page) {
  await page.evaluate(() => {
    history.replaceState(null, "", location.pathname + location.search);
    location.hash = "x=141&y=136&zoom=.5";
  });
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-camera-x",
    "141",
  );
  await freshHud(page);
}

test("train one Steward per Town Center and activate its visible economic domain", async ({
  page,
  request,
}, info) => {
  // Real-time simulation waits (Steward and villager training plus the prepaid
  // queue drain) take about 50 s on a fast renderer; browser-defaults draws
  // through slower software GL and takes about 85 s locally. CI runners are
  // slower again, so the earlier 150 s cap expired at the last assertion of an
  // otherwise healthy run.
  test.setTimeout(240_000);
  if (info.project.name === "canvas") await forceCanvas(page);
  if (info.project.name === "firefox-webgl2") await forceWebGl(page);
  // Optional capture uses only this checkout's own make dev DEV_PORT=8148.
  const capture =
    info.project.name === "firefox-webgl2"
      ? await readFile("../.cache/steward/capture.json", "utf8")
          .then((s) => JSON.parse(s) as { url: string })
          .catch(() => null)
      : null;
  if (capture && capture.url !== "http://127.0.0.1:8148/")
    throw new Error("Unexpected Steward capture origin");
  const base = capture?.url ?? "/";
  if (capture) await mkdir("../.cache/steward", { recursive: true });
  expect(
    (await request.post(`${base}maps/reset?scenario=steward-economy`)).status(),
  ).toBe(204);
  if (!capture || !(await request.get(`${base}asset-pack/manifest.json`)).ok())
    await gameAssets(page, true);
  await page.goto(`${base}?play=1`);
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page, true);
  // Retain one idle worker before automation starts. Once managed, farmers
  // move between HUD reads and pointer events; a click at an old position
  // selects the Farm instead. Recall its identity through the normal UI.
  await select(page, "Villager");
  await freshHud(page);
  const previous = (await actors(page)).find((a) => a.selected);
  if (!previous) throw new Error("Initial villager selection missing");
  // A retry can switch between villagers while the HUD still says Villager.
  // Exercise that same-kind transition before recording the group's identity.
  await select(page, "Villager", (actor) => actor.id !== previous.id);
  await expect(page.locator("#selection-task")).toHaveText("Idle");
  const workerIds = (await actors(page))
    .filter((a) => a.selected)
    .map((a) => a.id);
  expect(workerIds).toHaveLength(1);
  await page.keyboard.press("Control+1");
  // Check the saved identity before automation or footprint movement can act.
  await page.keyboard.press("Escape");
  await page.keyboard.press("1");
  await freshHud(page);
  await expect
    .poll(async () =>
      (await actors(page)).filter((a) => a.selected).map((a) => a.id),
    )
    .toEqual(workerIds);
  await centerTownCenter(page);
  await select(page, "Town Center");
  const train = page.locator("#train-steward");
  await expect(train).toBeEnabled();
  await expect(train).toHaveAttribute("title", /1000 food.*1000 gold/);
  // The starting scout can eat between the balance read and the order.
  await expect(page.locator("#food-upkeep")).toHaveText(`−${scoutUpkeep}/min`);
  const food = await foodBeforeScoutUpkeep(page);
  const gold = Number(await page.locator("#stockpile-gold").textContent());
  await train.click();
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(food - 1000);
  await expect(page.locator("#stockpile-gold")).toHaveText(String(gold - 1000));
  await expect(train).toBeDisabled();
  await expect
    .poll(async () => (await actors(page)).some((a) => a.kind === "Steward"), {
      timeout: 35_000,
    })
    .toBe(true);
  await select(page, "Steward");
  await expect(page.locator("#steward-status")).toContainText(
    "any owned Town Center",
  );
  const viewport = page.viewportSize();
  if (!viewport) throw new Error("Viewport missing");
  // Bring the King out from behind its Town Center using an ordinary move.
  await page.mouse.click(viewport.width / 2, viewport.height / 2 + 120, {
    button: "right",
  });
  await expect
    .poll(
      async () =>
        (await actors(page)).find((a) => a.kind === "Steward")?.y ?? 0,
    )
    .toBeGreaterThan(viewport.height / 2 + 70);
  await expect(page.locator("#selection-task")).toHaveText("Idle");
  if (capture)
    await page.screenshot({ path: "../.cache/steward/king-firefox.png" });
  await page.locator("#garrison").click();
  const castle = (await actors(page)).find(
    (a) => a.owned && a.kind === "TownCenter",
  );
  if (!castle) throw new Error("Town Center missing");
  // The scenario has two Town Centers. Only this one receives the Steward.
  await page.mouse.click(castle.x, castle.y, { button: "right" });
  await expect
    .poll(async () => (await actors(page)).some((a) => a.kind === "Steward"), {
      timeout: 20_000,
    })
    .toBe(false);
  await select(page, "Town Center", (actor) => actor.id === castle.id);
  const card = page.locator("#manager-card .manager-card");
  await expect(card.locator(".mc-chain")).toContainText("Steward");
  for (const crew of ["food", "wood", "gold", "stone"])
    await expect(card.locator(`[data-crew="${crew}"]`)).toBeVisible();
  await tab(page, "Details");
  await expect(page.locator("#garrison-count")).toHaveText("1 / 15");
  await expect(train).toBeDisabled();
  await expect(page.locator("#steward-domain")).toHaveAttribute(
    "data-active",
    "true",
  );
  await expect(page.locator("#steward-status")).toContainText("domain active");
  const controls = page.locator("#steward-controls");
  await expect(controls).toBeVisible();
  for (const name of [
    "Food weight",
    "Wood weight",
    "Gold weight",
    "Stone weight",
    "Villager cap",
    "Train villagers and fishing ships",
  ]) {
    await expect(page.getByLabel(name, { exact: true })).toBeInViewport();
  }
  await expect(
    page.getByRole("button", { name: "Dismiss idle villagers", exact: true }),
  ).toBeInViewport();

  await expect(page.getByLabel("Food weight", { exact: true })).toHaveValue(
    "45",
  );
  await page.getByLabel("Wood weight", { exact: true }).press("End");
  await expect(page.getByLabel("Wood weight", { exact: true })).toHaveValue(
    "100",
  );
  await freshHud(page);
  await page.getByLabel("Villager cap", { exact: true }).press("ArrowLeft");
  await page
    .getByLabel("Train villagers and fishing ships", { exact: true })
    .check();
  await expect(
    page.getByLabel("Train villagers and fishing ships", { exact: true }),
  ).toBeChecked();
  await expect(page.locator("#steward-status")).toContainText(
    "/99 villagers managed",
  );
  await page.keyboard.press("Escape");
  await select(page, "Town Center", (actor) => actor.id === castle.id);
  await expect(page.getByLabel("Wood weight", { exact: true })).toHaveValue(
    "100",
  );
  await expect(page.getByLabel("Villager cap", { exact: true })).toHaveValue(
    "99",
  );
  await expect(
    page.getByRole("button", { name: "Dismiss idle villagers", exact: true }),
  ).toBeEnabled();
  await centerVillage(page);
  await page.keyboard.press("1");
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  await expect
    .poll(async () =>
      (await actors(page)).filter((a) => a.selected).map((a) => a.id),
    )
    .toEqual(workerIds);
  await expect(page.locator("#steward-status")).toHaveText(
    "Managed by Steward",
  );
  if (capture)
    await page.screenshot({ path: "../.cache/steward/managed-firefox.png" });
  await centerTownCenter(page);
  await select(page, "Town Center", (actor) => actor.id === castle.id);
  const size = page.viewportSize();
  if (!size) throw new Error("Viewport missing");
  const outline = page.locator(
    '#steward-domain path[data-office="steward"][data-selected="true"]',
  );
  // The domain covers explored ground only (#1362), so its edge lies around
  // the village rather than at the far weighted diagonal, which is still black.
  await expect(outline).toBeVisible();
  await expect
    .poll(async () => {
      const path = (await outline.getAttribute("d")) ?? "";
      return [...path.matchAll(/[ML]([^,ML]+),([^ML]+)/g)].some(
        ([, x, y]) =>
          Number(x) > 0 &&
          Number(x) < size.width &&
          Number(y) > 0 &&
          Number(y) < size.height - 200,
      );
    })
    .toBe(true);
  if (capture)
    await page.screenshot({ path: "../.cache/steward/domain-firefox.png" });
  await centerTownCenter(page);
  // A zero cap leaves the next normally trained villager unmanaged. Exercise
  // the real dismiss button through the socket, rather than only its presence.
  await page.getByLabel("Villager cap", { exact: true }).press("Home");
  await page
    .getByLabel("Train villagers and fishing ships", { exact: true })
    .uncheck();
  await expect(page.locator("#steward-status")).toContainText(
    "training is off",
  );
  await expect(page.locator("#steward-status")).toContainText(
    "/0 villagers managed",
  );
  await page.keyboard.press("h");
  await expect(page.locator("#selection-name")).toHaveText("Town Center");
  // Turning automation off keeps prepaid villagers. The Steward now shares
  // their Town Center queue, so drain it before testing one manual entry.
  const production = page.locator("#production");
  await expect(production).toBeHidden({ timeout: 45_000 });
  await freshHud(page);
  // Wildlife has its own ID range. Compare the owned villager roster directly.
  const beforeTraining = new Set(
    (await actors(page))
      .filter((a) => a.owned && a.kind === "Villager")
      .map((a) => a.id),
  );
  await page.locator("#train-villager").click();
  await expect(production).toBeVisible();
  let recruitId = -1;
  await expect(async () => {
    const roster = await actors(page);
    // The last prepaid villager can appear in the HUD after the queue
    // empties. Exclude villagers seen while the manual recruit is still
    // in the queue, even if they pause on the way out.
    if (await production.isVisible()) {
      for (const actor of roster) {
        if (actor.owned && actor.kind === "Villager") {
          beforeTraining.add(actor.id);
        }
      }
      throw new Error("Manual villager is still in training");
    }
    const recruit = roster.find(
      (a) =>
        a.owned &&
        a.kind === "Villager" &&
        !beforeTraining.has(a.id) &&
        a.hp > 0,
    );
    if (!recruit) throw new Error("New villager has not left the Town Center");
    recruitId = recruit.id;
  }).toPass({ timeout: 20_000 });
  // An unmanaged villager still answers a foundation nearby, and the Steward
  // places Mills of his own, so the recruit may build before he stands idle.
  // Dismiss takes only a villager who is idle when the order arrives: press it
  // in the page on the very snapshot that shows him idle, once each time he
  // comes to rest.
  const dismiss = page.getByRole("button", {
    name: "Dismiss idle villagers",
    exact: true,
  });
  await expect(dismiss).toBeInViewport();
  await expect(dismiss).toBeEnabled();
  await dismiss.evaluate((button, id) => {
    const scene = document.getElementById("scene");
    if (!scene) throw new Error("Missing scene");
    let resting = false;
    const look = () => {
      const roster = JSON.parse(scene.dataset["actors"] ?? "[]") as Actor[];
      const recruit = roster.find((a) => a.id === id);
      if (!recruit) return;
      const idle = recruit.task === "Idle" && recruit.hp > 0;
      if (idle && !resting) (button as HTMLButtonElement).click();
      resting = idle;
    };
    new MutationObserver(look).observe(scene, {
      attributeFilter: ["data-actors"],
    });
    look();
  }, recruitId);
  await expect
    .poll(
      async () => (await actors(page)).find((a) => a.id === recruitId)?.hp,
      {
        timeout: 20_000,
      },
    )
    .toBe(0);
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.locator("#ungarrison").click();
  await expect(page.locator("#garrison-count")).toHaveText("0 / 15");
  await expect(controls).toBeHidden();
  await expect(page.locator("#steward-domain")).toHaveAttribute(
    "data-active",
    "false",
  );
  // A roaming Steward no longer reserves the Town Center that trained it.
  await expect(train).toBeEnabled();
  await expect
    .poll(async () =>
      (await actors(page)).some((a) => a.kind === "Steward" && a.hp > 0),
    )
    .toBe(true);
  // Without a seated Steward the Overview is the building's panel again.
  await tab(page, "Overview");
  await train.click();
  await expect(
    page.getByRole("button", { name: "Cancel Steward" }),
  ).toBeVisible();
  await expect(train).toBeDisabled();
  await page.getByRole("button", { name: "Cancel Steward" }).click();
  await expect(page.locator("#production")).toBeHidden();
  await expect(train).toBeEnabled();
});
