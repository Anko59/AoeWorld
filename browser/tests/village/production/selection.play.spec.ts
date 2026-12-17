import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { productionFixture } from "./fixture.js";
import { zoom } from "../../rendering/fixtures/bigview.js";
import { nativeMenu } from "../fixtures/native-menu.js";

test.setTimeout(90_000);

test("Town Center queue rows leave room for the garrison panel", async ({
  page,
}) => {
  await productionFixture(page, [
    { id: 40, kind: 0, x: 8185, y: 8190, queue: [0, 0] },
    { id: 41, kind: 0, x: 8195, y: 8188, queue: [0] },
  ]);
  const actor = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.id === 40),
  );
  if (!actor) throw new Error("Town Center missing");
  await page.mouse.dblclick(actor.x, actor.y);
  // Overview groups the queues by type; the per-building rows are Details.
  await page.locator("#tab-details").click();
  const queues = page.locator("#training-multi");
  const garrison = page.locator("#garrison-panel");
  await expect(queues.locator(".training-row")).toHaveCount(2);
  await expect(garrison).toBeVisible();
  const queueBox = await queues.boundingBox();
  const garrisonBox = await garrison.boundingBox();
  if (!queueBox || !garrisonBox) throw new Error("Selection panels missing");
  expect(queueBox.x + queueBox.width).toBeLessThanOrEqual(garrisonBox.x);
});

test("native queue rows keep both Town Center portraits individually selectable", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await productionFixture(
    page,
    [
      { id: 40, kind: 0, x: 8185, y: 8190, queue: [0, 0] },
      { id: 41, kind: 0, x: 8195, y: 8188, queue: [0] },
    ],
    0,
    0,
    { nativeMenu: true },
  );
  await expect(page.locator("#bottom-panel")).toHaveAttribute(
    "data-frame",
    "native",
  );
  const scene = page.locator("#scene");
  const first = await scene.evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.id === 40),
  );
  if (!first) throw new Error("Town Center missing");
  await page.mouse.dblclick(first.x, first.y);
  await page.locator("#tab-details").click();
  await expect(
    page.locator("#training-multi .training-row"),
    "stage-native-rows",
  ).toHaveCount(2);
  await expect(
    page.locator("#selected-icons .unit-token"),
    "stage-native-icons",
  ).toHaveCount(2);
  await page.locator('#selected-icons [data-unit-id="41"]').click();
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "1");
  await expect(
    page.locator("#production-queue .unit-token"),
    "stage-native-queue",
  ).toHaveCount(1);
});

test("desktop group training fills the available panel and pages every building", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const buildings = Array.from({ length: 16 }, (_, index) => 40 + index);
  await nativeMenu(page);
  await page.addScriptTag({
    path: new URL("../fixtures/selection-states.js", import.meta.url).pathname,
  });
  await page.waitForFunction(() => "__h" in window);
  await page.evaluate(
    (count) =>
      (
        window as unknown as { __h: { trainingGroup: (n: number) => void } }
      ).__h.trainingGroup(count),
    buildings.length,
  );
  await page.locator("#tab-details").click();

  const panel = page.getByRole("region", {
    name: "Building production queues",
  });
  const rows = panel.locator(".training-row");
  const next = panel.locator(".training-page");
  const pageIds = () =>
    rows.evaluateAll((entries) =>
      entries.map((row) => {
        const host = row.closest(".training-rows");
        const tokens = row.querySelector(".training-tokens");
        const title = row
          .querySelector(".training-site")
          ?.getAttribute("title");
        if (!host || !tokens || !title) throw new Error("Queue row incomplete");
        const box = host.getBoundingClientRect();
        const bounds = row.getBoundingClientRect();
        if (
          bounds.right > box.right + 1 ||
          bounds.bottom > box.bottom + 1 ||
          tokens.scrollWidth > tokens.clientWidth + 1
        )
          throw new Error(`Queue for ${title} overflows`);
        return Number(title.split(" · ")[1]);
      }),
    );

  let previousCapacity = 3;
  for (const [width, height] of [
    [1920, 1080],
    [2560, 1440],
  ] as const) {
    await page.setViewportSize({ width, height });
    await expect.poll(() => rows.count()).toBeGreaterThan(previousCapacity);
    const firstPage = await pageIds();
    previousCapacity = firstPage.length;
    const seen: number[] = [];
    while (seen.length < buildings.length) {
      const ids = await pageIds();
      expect(ids.length).toBeGreaterThan(0);
      for (const id of ids) expect(seen).not.toContain(id);
      seen.push(...ids);
      if (seen.length < buildings.length) await next.click();
    }
    expect(seen).toEqual(buildings);
    if (await next.isVisible()) await next.click();
    expect(await pageIds()).toEqual(firstPage);
  }
});

test("double-click selects on-screen owned production buildings and balances queues", async ({
  page,
}) => {
  const buildings = [
    { id: 40, kind: 6, x: 8185, y: 8190, queue: [7, 7] },
    { id: 41, kind: 6, x: 8195, y: 8188, queue: [] as number[] },
    { id: 42, kind: 6, x: 8190, y: 8197, queue: [2] },
    { id: 43, kind: 6, x: 8190, y: 8183, player: 1 },
    { id: 44, kind: 6, x: 8250, y: 8250 },
    { id: 45, kind: 10, x: 8199, y: 8194 },
  ];
  const { commands } = await productionFixture(page, buildings);
  const actor = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((a) => a.id === 40),
  );
  if (!actor) throw new Error("Barracks missing");
  await page.mouse.dblclick(actor.x, actor.y);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "3");
  await expect(page.locator("#selection-name")).toHaveText("Barracks x3");
  const selected = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        selected: boolean;
      }[]
    )
      .filter((a) => a.selected)
      .map((a) => a.id)
      .sort(),
  );
  expect(selected).toEqual([40, 41, 42]);
  await page.locator("#tab-details").click();
  const rows = page.locator("#training-multi .training-row");
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(0).locator(".unit-token")).toHaveCount(2);
  await expect(rows.nth(0).getByRole("button").first()).toHaveAccessibleName(
    "Cancel Man-at-Arms",
  );
  await expect(rows.nth(1)).toContainText("Empty");
  await expect(rows.nth(2).locator(".unit-token")).toHaveCount(1);
  await expect(page.locator("#production-queue")).toBeHidden();
  for (const width of [1280, 900]) {
    await page.setViewportSize({ width, height: 720 });
    expect(
      await rows.evaluateAll((entries) => {
        const portraits = document.querySelector("#selected-icons");
        const selection = document.querySelector("#selection-content");
        if (!portraits || !selection) {
          throw new Error("Selection panel or portraits missing");
        }
        const icons = portraits.getBoundingClientRect();
        const panel = selection.getBoundingClientRect();
        let bottom = panel.top;
        return entries.every((entry) => {
          const row = entry.getBoundingClientRect();
          const tokens = entry.querySelector(".training-tokens");
          const clear =
            row.top >= bottom - 1 &&
            row.top >= icons.bottom - 1 &&
            row.bottom <= panel.bottom + 1 &&
            row.height >= 16 &&
            tokens &&
            tokens.scrollWidth <= tokens.clientWidth;
          bottom = row.bottom;
          return clear;
        });
      }),
      `queue rows and selection portraits fit at ${width}px`,
    ).toBe(true);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect(page.locator("#train-villager")).toBeEnabled();
  await expect(page.locator("#train-spearman")).toBeVisible();
  for (let count = 1; count <= 5; count++) {
    await page.locator("#train-villager").click();
    await expect
      .poll(() => commands.filter((c) => c[0] === 5).length)
      .toBe(count);
  }
  expect(commands.filter((c) => c[0] === 5).map((c) => c[2])).toEqual([
    41, 41, 42, 40, 41,
  ]);
  await expect(rows.nth(0).locator(".unit-token")).toHaveCount(3);
  await expect(rows.nth(1).locator(".unit-token")).toHaveCount(3);
  await expect(rows.nth(2).locator(".unit-token")).toHaveCount(2);
  // Strategic picking must leave the production group intact, then hand
  // ordinary double-click building picking back to the sprite view.
  await page.mouse.move(640, 300);
  await zoom(page, 3000, "map");
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "3");
  await zoom(page, -3000, "sprites");
  const restored = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((a) => a.id === 40),
  );
  if (!restored) throw new Error("Barracks missing after strategic view");
  await page.mouse.dblclick(restored.x, restored.y);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "3");
});

async function showQueue(page: Page, entries: number[][]) {
  await nativeMenu(page);
  await page.addScriptTag({
    path: new URL("../fixtures/selection-states.js", import.meta.url).pathname,
  });
  await page.waitForFunction(
    () => "queueTimeline" in ((window as unknown as { __h?: object }).__h ?? {}),
  );
  await page.evaluate(
    (units) =>
      (
        window as unknown as {
          __h: { queueTimeline: (e: number[][]) => Promise<void> };
        }
      ).__h.queueTimeline(units),
    entries,
  );
}

test("the queue overview ends at the sum of its items and Details compresses after 6:00", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  // Twelve 30-second units (6:00), then two 5-minute units: the queue ends at 16:00.
  const entries = [
    ...Array.from({ length: 12 }, (_, slot) => [slot + 1, 0, 7, 30]),
    [13, 0, 8, 300],
    [14, 0, 8, 300],
  ];
  await showQueue(page, entries);
  // Overview: one icon per unit (the head is the 64px portrait), each batch's first icon carries its ×count.
  await expect(page.locator("#production-label")).toContainText("Training");
  await expect(page.locator("#production-left")).toHaveText("0:30 left");
  await expect(page.locator("#production-queue .unit-token")).toHaveCount(14);
  await expect(page.locator("#production-queue .batch-count")).toHaveText([
    "×12",
    "×2",
  ]);
  await expect(page.locator("#production-length")).toHaveText(
    "queue ends 16:00",
  );
  // Details: one run per batch; the axis is linear to 6:00 (78%), then compressed.
  await page.locator("#tab-details").click();
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-view",
    "details",
  );
  const runs = page.locator("#production-timeline .tl-run");
  await expect(runs).toHaveCount(2);
  await expect(runs.nth(0).locator("b")).toHaveText("×12");
  await expect(runs.nth(1).locator("b")).toHaveText("×2");
  await expect(runs.nth(1)).toHaveAttribute("style", /left:78\.00%/);
  const marks = page.locator("#production-timeline .tl-mark");
  await expect(marks.nth(5)).toHaveText("6:00");
  await expect(marks.nth(5)).toHaveAttribute("style", /left:78\.00%/);
  // 15:00 sits on the compressed scale: 78% + 22% * (900 - 360) / (960 - 360).
  await expect(marks.nth(6)).toHaveText("15:00");
  await expect(marks.nth(6)).toHaveAttribute("style", /left:97\.80%/);
  await expect(page.locator("#production-timeline .tl-end")).toHaveText(
    "queue ends 16:00",
  );
});

// Kind codes follow menu/catalog.js buildingKinds order.
const BARRACKS = 6;
const ARCHERY_RANGE = 10;
// Training-kind codes: Archer 4, Man-at-Arms 7.
test("several production buildings show one Overview row per type", async ({
  page,
}) => {
  await productionFixture(page, [
    { id: 40, kind: BARRACKS, x: 8185, y: 8190, queue: [7, 7] },
    { id: 41, kind: BARRACKS, x: 8195, y: 8188, queue: [7] },
    { id: 42, kind: BARRACKS, x: 8190, y: 8197, queue: [] },
    { id: 43, kind: ARCHERY_RANGE, x: 8199, y: 8194, queue: [4] },
    { id: 44, kind: ARCHERY_RANGE, x: 8194, y: 8184, queue: [4, 4] },
  ]);
  type Actor = { id: number; x: number; y: number };
  const readActors = async (): Promise<Actor[]> =>
    page
      .locator("#scene")
      .evaluate((canvas) =>
        (
          JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as Actor[]
        ).filter((actor) => [40, 41, 42, 43, 44].includes(actor.id)),
      );
  let actors: Actor[] = [];
  // Screen positions move while the camera settles; click only once stable.
  let previous = "";
  await expect
    .poll(
      async () => {
        actors = await readActors();
        const key = actors.map((a) => `${a.x},${a.y}`).join(";");
        const stable = actors.length === 5 && key === previous;
        previous = key;
        return stable;
      },
      { timeout: 20_000 },
    )
    .toBe(true);
  // Double-click selects every visible Barracks; the Archery Ranges join
  // with Shift-click, which toggles a building into the selection
  // (village/picking/select.rs). Box selection picks units only.
  const byId = (id: number) => {
    const actor = actors.find((a) => a.id === id);
    if (!actor) throw new Error(`building ${id} missing from actors`);
    return actor;
  };
  await page.mouse.dblclick(byId(40).x, byId(40).y);
  await expect(
    page.locator("#selection"),
    "stage-dblclick-barracks",
  ).toHaveAttribute("data-count", "3", { timeout: 10_000 });
  for (const [id, count] of [
    [43, "4"],
    [44, "5"],
  ] as const) {
    // A Shift-click toggles a building into the selection; dispatch it on
    // the canvas (real pointer capture is flaky under CDP modifiers).
    const scene = page.locator("#scene");
    const point = { clientX: byId(id).x, clientY: byId(id).y };
    await scene.dispatchEvent("pointerdown", {
      ...point,
      button: 0,
      pointerId: 7,
      shiftKey: true,
    });
    await scene.dispatchEvent("pointerup", {
      ...point,
      button: 0,
      pointerId: 7,
      shiftKey: true,
    });
    await expect(
      page.locator("#selection"),
      `stage-shift-${id}`,
    ).toHaveAttribute("data-count", count, { timeout: 10_000 });
  }
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "5");

  const overview = page.locator("#buildings-overview");
  await expect(overview).toBeVisible();
  await expect(page.locator("#training-multi")).toBeHidden();
  const rows = overview.locator(".bov-row");
  await expect(rows).toHaveCount(2);
  const barracks = rows.filter({ hasText: "Barracks ×3" });
  const ranges = rows.filter({ hasText: "Archery Range ×2" });
  await expect(barracks).toHaveCount(1);
  await expect(ranges).toHaveCount(1);
  // Portraits carry the counts of the units being trained in that type.
  await expect(barracks.locator(".bov-prod")).toHaveCount(1);
  await expect(barracks.locator(".bov-prod")).toContainText("3");
  await expect(ranges.locator(".bov-prod")).toContainText("3");
  await expect(barracks.locator(".bov-idle")).toHaveCount(1, {
    timeout: 5_000,
  });
  await expect(barracks.locator(".bov-idle")).toHaveText("1 idle", {
    timeout: 5_000,
  });
  await expect(ranges.locator(".bov-idle")).toHaveCount(0);
  await expect(barracks.locator(".bov-progress")).toBeVisible();

  // Details keeps the per-building queues this panel groups in Overview.
  await page.locator("#tab-details").click();
  await expect(overview).toBeHidden();
  await expect(page.locator("#training-multi")).toBeVisible();
  await page.locator("#tab-overview").click();
  await expect(overview).toBeVisible();
  await expect(page.locator("#training-multi")).toBeHidden();
});

test("the camel queue belongs only to the Stable training it", async ({
  page,
}) => {
  const stable = 11;
  const camel = 50;
  await productionFixture(
    page,
    [
      { id: 40, kind: stable, x: 8185, y: 8190, queue: [camel] },
      { id: 41, kind: stable, x: 8195, y: 8188, queue: [] },
    ],
    2,
    2 ** 2 + 2 ** 14,
  );
  const actors = await page.locator("#scene").evaluate(
    (canvas) =>
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[],
  );
  for (const id of [40, 41, 40]) {
    const site = actors.find((actor) => actor.id === id);
    if (!site) throw new Error("Missing Stable " + id);
    await page.mouse.click(site.x, site.y);
    await expect(page.locator("#selection-name")).toHaveText("Stable");
    await expect(page.locator("#commands [id^=train-]").first()).toBeVisible();
    await expect(page.locator("#building-hp")).toHaveText("1000 / 1000 HP");
    await expect(page.locator("#selection-chips")).not.toContainText(/idle/i);
    if (id === 40) {
      await expect(page.locator("#production-label")).toContainText("Camel");
    } else {
      await expect(page.locator("#production")).toBeHidden();
      await expect(page.locator("#selection")).not.toContainText("Camel");
    }
  }
});

test("the 1:00 mark hits the third Barracks batch starting at 0:43", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await showQueue(page, [
    [1, 0, 2, 21],
    [2, 0, 6, 22],
    [3, 0, 2, 21],
  ]);
  await page.locator("#tab-details").click();
  const mark = page.locator(".tl-mark");
  await expect(mark).toHaveText("1:00");
  expect(
    await mark.evaluate((node) => {
      const box = node.getBoundingClientRect();
      const run = document.querySelectorAll(".tl-run")[2];
      if (!run) throw new Error("Missing third batch");
      const start = node.parentElement?.getBoundingClientRect().x ?? NaN;
      const expected = start + ((box.x + box.width / 2 - start) * 43) / 60;
      if (Math.abs(run.getBoundingClientRect().x - expected) > 1) return false;
      const y = run.getBoundingClientRect().top + 18;
      return run.contains(document.elementFromPoint(box.x + box.width / 2, y));
    }),
  ).toBe(true);
});
