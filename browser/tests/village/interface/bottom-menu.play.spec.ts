import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { freshHud } from "../fixtures/resources.js";
import { gameAssets } from "../../game-assets.js";
import { box, nativeMenu } from "../fixtures/native-menu.js";
import { inputFixture } from "../input/fixture.js";
import { villagerCombat } from "../../wire/combat.js";

test("the desktop command card uses square tiles and readable labels", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await nativeMenu(page);
  const villager = await page.locator("#scene").evaluate(
    (node) =>
      (
        JSON.parse(node.getAttribute("data-actors") ?? "[]") as {
          kind: string;
          x: number;
          y: number;
        }[]
      )
        .filter((actor) => actor.kind === "Villager")
        .sort((a, b) => b.x - a.x)[0],
  );
  if (!villager) throw new Error("Missing villager");
  await page.mouse.click(villager.x, villager.y - 7);
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  for (const [width, height] of [
    [1920, 1080],
    [2560, 1440],
  ] as const) {
    await page.setViewportSize({ width, height });
    const tiles = await page.locator("#command-grid > *").evaluateAll((nodes) =>
      nodes.map((node) => {
        const { width, height } = node.getBoundingClientRect();
        return { width, height };
      }),
    );
    expect(tiles).toHaveLength(15);
    for (const tile of tiles) {
      expect(tile.width).toBeGreaterThanOrEqual(48);
      expect(tile.height).toBe(tile.width);
    }
    const selection = await box(page, "#selection");
    const minimap = await box(page, "#minimap");
    expect(selection.x + selection.width).toBeLessThan(minimap.x);
    expect(minimap.x + minimap.width).toBeCloseTo(width);
    const hint = await box(page, "#command-hint");
    const commands = await box(page, "#commands");
    expect(hint.y + hint.height).toBeLessThan(commands.y + commands.height - 8);
    for (const [selector, size] of [
      ["#command-context", 13],
      ["#command-hint", 12],
      ["#selection-name", 20],
    ] as const) {
      const style = await page.locator(selector).evaluate((node) => {
        const css = getComputedStyle(node);
        return {
          size: parseFloat(css.fontSize),
          weight: Number(css.fontWeight),
        };
      });
      expect(style.size, selector).toBeGreaterThanOrEqual(size);
      expect(style.weight, selector).toBeGreaterThanOrEqual(600);
    }
  }
});

test("the minimap map keeps filling the diamond rectangle at far zoom", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await nativeMenu(page);
  const close = await box(page, "#minimap-map");
  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  await expect(page.locator("html")).toHaveAttribute(
    "data-lod",
    /^(map|markers)$/,
  );
  // The first far view plays the cockpit reveal, which slides #minimap up 12px
  // over 0.8s (reveal.css). It starts asynchronously after data-lod flips (the
  // identity digest is awaited first), so wait for it to be recorded as shown
  // and then finished; measuring mid-slide moved the map 2px off the frame.
  await page.waitForFunction(
    () => sessionStorage.getItem("aoeworld.cockpit-reveal") !== null,
  );
  await expect(page.locator("html")).not.toHaveAttribute(
    "data-cockpit-reveal",
    /.+/,
    { timeout: 15_000 },
  );
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document.getElementById("minimap")?.getAnimations({ subtree: true })
            .length,
      ),
    )
    .toBe(0);
  const minimap = await box(page, "#minimap");
  const map = await box(page, "#minimap-map");
  const view = await box(page, "#minimap-view");
  const expected = { x: 50.5, y: 12, width: 346, height: 188 };
  expect(Math.abs(map.x - (minimap.x + expected.x))).toBeLessThan(1.2);
  expect(Math.abs(map.y - (minimap.y + expected.y))).toBeLessThan(1.2);
  expect(Math.abs(map.width - expected.width)).toBeLessThan(1.2);
  expect(Math.abs(map.height - expected.height)).toBeLessThan(1.2);
  // The far-zoom view layer covers the whole map rectangle, not a patch of it.
  for (const key of ["x", "y", "width", "height"] as const)
    expect(Math.abs(view[key] - map[key])).toBeLessThan(1.2);
  for (const key of ["width", "height"] as const)
    expect(Math.abs(map[key] - close[key])).toBeLessThan(1.2);
});

test("an enemy portrait uses the colour its sprites are rendered with", async ({
  page,
}) => {
  test.setTimeout(90_000);
  // Player 0 chooses red: the renderer swaps red and blue, so player 1 is blue.
  await page.addInitScript(() =>
    sessionStorage.setItem("aoeworld.player-colour", "red"),
  );
  await page.setViewportSize({ width: 1280, height: 900 });
  await nativeMenu(page, true);
  await freshHud(page);
  const actor = await page.locator("#scene").evaluate((el) =>
    (
      JSON.parse(el.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((a) => a.id === 1),
  );
  if (!actor) throw new Error("No foreign villager");
  await page.mouse.click(actor.x, actor.y - 10);
  await expect(page.locator("#selection-owner")).toHaveText("Ashford");
  await expect(page.locator("#selection-portrait .art-icon")).toHaveAttribute(
    "style",
    /--tint:rgb\(65,145,245\)/,
  );
});

// Evidence with the owner's local pack: skipped on public CI where it is absent.

test("native minimap button groups fit at every HUD scale", async ({
  page,
}) => {
  await nativeMenu(page);
  for (const [width, height] of [
    [1280, 720],
    [1920, 1080],
    [1100, 700],
    [900, 600],
    [3840, 2160],
  ] as const) {
    await page.setViewportSize({ width, height });
    const minimap = await box(page, "#minimap");
    const tolerance = 1.2;
    // The four groups remain within the frame across native HUD scale steps.
    for (const id of [
      "town-center",
      "recenter",
      "overview-toggle",
      "grid",
      "carry-indicators",
      "fullscreen",
      "minimap-zoom",
    ]) {
      const rect = await box(page, `#${id}`);
      expect(rect.x).toBeGreaterThanOrEqual(minimap.x - tolerance);
      expect(rect.y).toBeGreaterThanOrEqual(minimap.y - tolerance);
      expect(rect.x + rect.width).toBeLessThanOrEqual(
        minimap.x + minimap.width + tolerance,
      );
      expect(rect.y + rect.height).toBeLessThanOrEqual(
        minimap.y + minimap.height + tolerance,
      );
    }
    const townCenter = await box(page, "#town-center");
    const recenter = await box(page, "#recenter");
    // Each group is a round socket: its buttons stack, sharing one column.
    expect(Math.abs(townCenter.x - recenter.x)).toBeLessThan(tolerance);
    expect(
      Math.abs(recenter.y - (townCenter.y + townCenter.height)),
    ).toBeLessThan(tolerance);
  }
});

// The selection centre's shell (#1989): the identity column with its record,
// the order chips, and the Overview | Details tabs (click and Tab key).
test("the selection shell shows the identity, the record and the two views", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await nativeMenu(page);
  const villager = await page.locator("#scene").evaluate(
    (node) =>
      (
        JSON.parse(node.getAttribute("data-actors") ?? "[]") as {
          kind: string;
          x: number;
          y: number;
        }[]
      )
        .filter((actor) => actor.kind === "Villager")
        .sort((a, b) => b.x - a.x)[0],
  );
  if (!villager) throw new Error("Missing villager");
  await page.mouse.click(villager.x, villager.y - 7);
  await expect(page.locator("#selection-name")).toHaveText("Villager");

  const identity = await page.locator("#selection-heading").boundingBox();
  const body = await page.locator("#selection-content").boundingBox();
  if (!identity || !body)
    throw new Error("Missing identity column or content slot");
  expect(identity.x + identity.width).toBeLessThanOrEqual(body.x + 1);

  const cells = page.locator("#selection-record .rec-cell:visible");
  await expect(cells).toHaveCount(3);
  await expect(page.getByRole("tab", { name: "Overview" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  expect(
    await page.locator("#selection-chips .chip").count(),
    "Overview chips",
  ).toBeLessThanOrEqual(3);

  await page.getByRole("tab", { name: "Details" }).click();
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-view",
    "details",
  );
  await expect(cells).toHaveCount(6);

  // Tab flips the view while the centre has the keyboard.
  await page.keyboard.press("Tab");
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-view",
    "overview",
  );
  await expect(cells).toHaveCount(3);
});

test("stat seal axis normalisation clamps each stat to its fixed maximum", async ({
  page,
}) => {
  await page.goto("/");
  const result = await page.evaluate(async () => {
    const source = "/interface/selection/stat-seal.js";
    const seal = (await import(source)) as {
      SEAL_MAXIMA: Record<string, number>;
      axisFraction: (key: string, value: number | null) => number | null;
      sealAxes: (
        actor: Record<string, unknown>,
      ) => { key: string; value: number | null }[];
    };
    const axes = (kind: string) =>
      seal
        .sealAxes({
          kind,
          attack: 4,
          melee: 0,
          pierce: 1,
          range: 1,
          maxHp: 40,
        })
        .map((axis) => [axis.key, axis.value] as const);
    return {
      half: seal.axisFraction("attack", 12.5),
      over: seal.axisFraction("hp", 9999),
      under: seal.axisFraction("melee", -3),
      missing: seal.axisFraction("speed", null),
      militia: axes("Militia"),
      villagerSixth: axes("Villager")[5]?.[0],
    };
  });
  expect(result).toEqual({
    half: 0.5,
    over: 1,
    under: 0,
    missing: null,
    militia: [
      ["attack", 4],
      ["melee", 0],
      ["pierce", 1],
      ["range", 1],
      ["speed", null],
      ["hp", 40],
    ],
    villagerSixth: "workrate",
  });
});

// The stat seal (#1993): one selected Militia shows the hexagon radar in
// Overview, with the attack at its vertex taken from the actor data.
test("a single selected Militia shows its stat seal in Overview", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await gameAssets(page);
  expect(
    (await page.request.post("/maps/reset?scenario=general-army")).status(),
  ).toBe(204);
  await page.goto(
    "/?play=1&scenario=general-army#x=106&y=128&zoom=0.5&renderer=webgl2",
  );
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  type Actor = {
    kind: string;
    x: number;
    y: number;
    hp: number;
    owned: boolean;
    attack: number;
  };
  const actors = async (): Promise<Actor[]> =>
    JSON.parse(
      (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
    ) as Actor[];
  let attack: number | undefined;
  // The first snapshot can arrive after "connected": poll the actor data,
  // clicking the soldier as its rendered position settles (the offices
  // spec's select pattern).
  await expect(async () => {
    await freshHud(page);
    const soldier = (await actors()).find(
      (actor) => actor.owned && actor.kind === "Militia" && actor.hp > 0,
    );
    if (!soldier) throw new Error("Militia is outside the camera");
    await page.mouse.click(soldier.x, soldier.y);
    await freshHud(page);
    expect(
      (await actors()).find((actor) => actor.kind === "Militia" && actor.owned)
        ?.attack,
    ).toBeGreaterThan(0);
    expect(await page.locator("#selection-name").textContent()).toBe("Militia");
  }).toPass({ timeout: 30_000, intervals: [300] });
  // Combat stats ride only on the selected actor's record, so read the
  // attack back once the soldier is selected.
  await expect
    .poll(async () => {
      await freshHud(page);
      const value =
        (await actors()).find(
          (actor) => actor.owned && actor.kind === "Militia",
        )?.attack ?? 0;
      if (value > 0) attack = value;
      return value;
    })
    .toBeGreaterThan(0);
  const seal = page.locator("#stat-seal");
  await expect(seal).toBeVisible();
  await expect(seal.locator(".seal-vertex")).toHaveCount(6);
  await expect(seal.locator('.seal-vertex[data-stat="attack"] b')).toHaveText(
    String(attack),
  );
  await page.getByRole("tab", { name: "Details" }).click();
  await expect(seal.locator(".seal-fill")).toBeVisible();
  await expect(page.locator("#selection-stats")).toContainText("Reload");
  await expect(page.locator("#selection-stats")).not.toContainText(
    /undefined|NaN/,
  );
  await page.getByRole("tab", { name: "Overview" }).click();
  await expect(seal).toBeVisible();
});

// Army stacks (#1996): a mixed selection shows one stack per kind with a
// health histogram instead of one token per unit; clicking a stack keeps
// only that kind.
test("mixed units show one stack per kind and clicking selects that kind", async ({
  page,
}) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  const woundedArcher = [...villagerCombat];
  woundedArcher[0] = 10; // 10 of 25 hp: the middle histogram bucket
  await inputFixture(page, "webgl2", [], false, 0, undefined, {
    ownedUnits: [
      { id: 100, x: 8180, y: 8200, kind: 2 },
      { id: 101, x: 8183, y: 8202, kind: 2 },
      { id: 102, x: 8186, y: 8200, kind: 2 },
      { id: 110, x: 8190, y: 8202, kind: 4 },
      { id: 111, x: 8193, y: 8200, kind: 4, combat: woundedArcher },
      { id: 112, x: 8196, y: 8202, kind: 1 },
      { id: 200, x: 8182, y: 8206, kind: 0 },
      { id: 201, x: 8185, y: 8207, kind: 0 },
    ],
  });
  const scene = page.locator("#scene");
  const mine = () =>
    scene.evaluate((node) =>
      (
        JSON.parse(node.getAttribute("data-actors") ?? "[]") as {
          id: number;
          x: number;
          y: number;
        }[]
      ).filter((actor) => actor.id >= 100),
    );
  await expect.poll(async () => (await mine()).length).toBe(8);
  await freshHud(page);
  const all = await mine();
  const actors = all.filter((a) => a.id < 200);
  const villagers = all.filter((a) => a.id >= 200);
  const drag = async (group: { x: number; y: number }[]) => {
    await page.mouse.move(
      Math.min(...group.map((a) => a.x)) - 8,
      Math.min(...group.map((a) => a.y)) - 8,
    );
    await page.mouse.down();
    await page.mouse.move(
      Math.max(...group.map((a) => a.x)) + 8,
      Math.max(...group.map((a) => a.y)) + 8,
      { steps: 5 },
    );
    await page.mouse.up();
  };
  // A villager group draws one token per unit first; the stacks that
  // replace them must not leave those tokens behind for a later single unit.
  await drag(villagers);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "2");
  await expect
    .poll(() => page.locator("#selected-icons > *").count())
    .toBeGreaterThan(0);
  await drag(actors);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "6");
  await expect(page.getByRole("button", { name: "Militia 3" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Archer 2" })).toBeVisible();
  const bars = await page
    .locator('.army-stack[data-stack-kind="Archer"] .stack-bar')
    .evaluateAll((nodes) =>
      nodes.map((node) => Number(node.getAttribute("data-count"))),
    );
  expect(bars).toHaveLength(5);
  expect(bars.reduce((sum, n) => sum + n, 0)).toBe(2);
  expect(bars[2]).toBe(1); // the wounded Archer
  expect(bars[4]).toBe(1); // the healthy Archer
  // Bar heights follow the counts: a filled bucket stands taller than an
  // empty one, and both filled Archer buckets match.
  const heights = await page
    .locator('.army-stack[data-stack-kind="Archer"] .stack-bar')
    .evaluateAll((nodes) =>
      nodes.map((node) => node.getBoundingClientRect().height),
    );
  if (heights[0] === undefined) throw new Error("Missing health histogram");
  expect(heights[4]).toBeGreaterThan(heights[0] * 2);
  expect(Math.abs((heights[2] ?? 0) - (heights[4] ?? 0))).toBeLessThan(1);
  // Every stack lies inside the selection panel, none clipped by the old
  // multi-selection column cap.
  await expect(page.locator("#selected-stacks")).toHaveCSS("max-width", "none");
  // More kinds than fit scroll instead of being clipped.
  await expect(page.locator("#selected-stacks")).toHaveCSS(
    "overflow-y",
    "auto",
  );
  const panel = await page.locator("#selection-content").boundingBox();
  for (const name of ["Militia 3", "Archer 2"]) {
    const box = await page.getByRole("button", { name }).boundingBox();
    expect(box && panel && box.x + box.width <= panel.x + panel.width + 1).toBe(
      true,
    );
  }
  await page.getByRole("button", { name: "Militia 3" }).click();
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "3");
  await expect(page.locator("#selection-name")).toHaveText("Militia x3");
  // Back to the army, then its one-unit stack: a single card, no tokens.
  await drag(actors);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "6");
  await page.getByRole("button", { name: "Scout Cavalry 1" }).click();
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "1");
  await expect(page.locator("#selected-icons > *")).toHaveCount(0);
});
