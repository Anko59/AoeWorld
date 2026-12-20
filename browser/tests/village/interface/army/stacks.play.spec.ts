import { expect, type Page } from "@playwright/test";
import { test } from "../../../../server.js";
import { freshHud } from "../../fixtures/resources.js";
import { inputFixture } from "../../input/fixture.js";
import { villagerCombat } from "../../../wire/combat.js";

// Army stacks (#1996): one stack per kind with a 10-bucket health histogram,
// a work strip for villagers, class folding past eight kinds, the Details
// board and table, the hover slip and the Ctrl / Alt click rules.

type Spawn = {
  id: number;
  x: number;
  y: number;
  kind: number;
  combat?: number[];
};

// A tail with the given hp (below 128, one byte) and max hp.
const tail = (hp: number, max: number) => {
  const combat = [...villagerCombat];
  combat[0] = hp;
  combat[1] = max;
  return combat;
};

// kind code -> [wire kind, max hp used by the fixture tail]
const MIX: [number, number, number][] = [
  [0, 60, 25], // Villager x60
  [1, 50, 45], // Scout Cavalry x50
  [2, 50, 40], // Militia x50
  [4, 40, 25], // Archer x40
  [5, 40, 25], // Skirmisher x40
  [6, 30, 45], // Spearman x30
  [12, 30, 100], // Knight x30
];

function mixedArmy(): Spawn[] {
  const units: Spawn[] = [];
  let id = 100;
  for (const [kind, count, max] of MIX) {
    for (let i = 0; i < count; i++, id++) {
      const column = (id - 100) % 20;
      const row = Math.floor((id - 100) / 20);
      // Every third unit is hurt, spread over the buckets.
      const hp =
        i % 3 === 0 ? Math.max(1, Math.round((max * ((i % 9) + 1)) / 10)) : max;
      units.push({
        id,
        x: 8180.5 + column,
        y: 8196.5 + row,
        kind,
        combat: tail(hp, max),
      });
    }
  }
  return units;
}

async function boxSelect(page: Page, count: number) {
  await expect
    .poll(async () => (await actorsOf(page)).length, { timeout: 30_000 })
    .toBeGreaterThanOrEqual(Math.min(count, 100));
  // Markers that overlap are listed once; the box around the listed ones holds the rest.
  const actors = await actorsOf(page);
  await page.mouse.move(
    Math.min(...actors.map((a) => a.x)) - 10,
    Math.min(...actors.map((a) => a.y)) - 14,
  );
  await page.mouse.down();
  await page.mouse.move(
    Math.max(...actors.map((a) => a.x)) + 10,
    Math.max(...actors.map((a) => a.y)) + 6,
    { steps: 8 },
  );
  await page.mouse.up();
}

const actorsOf = (page: Page) =>
  page.locator("#scene").evaluate((node) =>
    (
      JSON.parse(node.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).filter((actor) => actor.id >= 100),
  );

async function army(page: Page, units: Spawn[]) {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await inputFixture(page, "webgl2", [], false, 0, undefined, {
    ownedUnits: units,
  });
  await page.evaluate(() => {
    location.hash = "x=8190&y=8203&zoom=.6";
  });
  await freshHud(page);
}

const stacks = (page: Page) => page.locator(".army-stack[data-stack-kind]");

// The fixture adds three own units to the 300 (a Scout and two Villagers).
test("303 mixed units: seven stacks, counts and histograms add up, details and table views", async ({
  page,
}) => {
  await army(page, mixedArmy());
  await boxSelect(page, 300);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "303");
  await expect(stacks(page)).toHaveCount(7);

  const counts = await stacks(page).evaluateAll((nodes) =>
    nodes.map((node) => ({
      kind: node.getAttribute("data-stack-kind"),
      count: Number(node.getAttribute("data-count")),
      bars: [...node.querySelectorAll(".stack-bar")].map((bar) =>
        Number(bar.getAttribute("data-count")),
      ),
      work: [...node.querySelectorAll(".stack-work i")].map((segment) =>
        Number(segment.getAttribute("data-count")),
      ),
    })),
  );
  expect(counts.reduce((sum, stack) => sum + stack.count, 0)).toBe(303);
  // Villagers first, then by count.
  expect(counts.map((stack) => stack.kind)).toEqual([
    "Villager",
    "Scout",
    "Militia",
    "Archer",
    "Skirmisher",
    "Knight",
    "Spearman",
  ]);
  for (const stack of counts) {
    if (stack.kind === "Villager") {
      // Work strip instead of a histogram; its segments add up to the stack.
      expect(stack.bars).toHaveLength(0);
      expect(stack.work.reduce((sum, n) => sum + n, 0)).toBe(62);
    } else {
      expect(stack.bars).toHaveLength(10);
      expect(stack.bars.reduce((sum, n) => sum + n, 0)).toBe(stack.count);
    }
  }
  // The hurt units are spread over the low buckets, the rest stand in the last.
  const knight = counts.find((stack) => stack.kind === "Knight");
  expect(knight?.bars[9]).toBeGreaterThan(10);
  expect(knight?.bars.slice(0, 9).some((n) => n > 0)).toBe(true);

  // Overview holds up to three chips and a stat line stays hidden.
  expect(
    await page.locator("#selection-chips .chip").count(),
  ).toBeLessThanOrEqual(3);
  await expect(stacks(page).first().locator(".stack-stats")).toBeHidden();

  await page.getByRole("tab", { name: "Details" }).click();
  await expect(stacks(page).nth(5).locator(".stack-stats")).toBeVisible();
  await expect(page.locator(".army-strength")).toBeVisible();
  await expect(page.locator(".army-strength")).toContainText("Health left");
  await expect(page.locator(".army-strength")).toContainText("Damage / s");

  await page.getByRole("button", { name: "Table view" }).click();
  await expect(page.locator(".army-table")).toBeVisible();
  await expect(page.locator(".army-table tbody tr")).toHaveCount(7);
  await expect(page.locator(".army-board")).toBeHidden();
  await page.getByRole("button", { name: "Board view" }).click();
  await expect(stacks(page).first()).toBeVisible();
});

test("hovering a stack opens the parchment slip with the stat seal and click rules", async ({
  page,
}) => {
  await army(page, mixedArmy());
  await boxSelect(page, 300);
  await expect(stacks(page)).toHaveCount(7);
  await page.getByRole("tab", { name: "Details" }).click();
  await stacks(page).nth(5).hover();
  const slip = page.locator("#stack-slip");
  await expect(slip).toBeVisible();
  await expect(slip).toContainText("Knight ×30");
  await expect(slip).toContainText("% health");
  await expect(slip).toContainText("hurt");
  await expect(slip.locator(".seal-svg")).toBeVisible();
  await expect(slip).toContainText("Ctrl: only the hurt ones");
  await page.mouse.move(700, 300);
  await expect(slip).toBeHidden();
});

test("click rules: plain keeps the kind, Ctrl keeps only the hurt, Alt splits into a control group", async ({
  page,
}) => {
  await army(page, mixedArmy());
  const knights = () => stacks(page).nth(5);
  await boxSelect(page, 300);
  await expect(stacks(page)).toHaveCount(7);

  const hurtKnights = await knights().evaluate((node) => {
    const bars = [...node.querySelectorAll(".stack-bar")].map((bar) =>
      Number(bar.getAttribute("data-count")),
    );
    return bars.slice(0, 9).reduce((sum, n) => sum + n, 0);
  });
  expect(hurtKnights).toBeGreaterThan(0);
  await knights().click({ modifiers: ["Control"] });
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-count",
    String(hurtKnights),
  );

  await boxSelect(page, 300);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "303");
  await stacks(page)
    .nth(3)
    .click({ modifiers: ["Alt"] });
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "40");
  // The split took the first free control group: selecting something else and
  // pressing 1 brings the Archers back.
  await boxSelect(page, 300);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "303");
  await stacks(page).nth(0).click({ modifiers: [] });
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "62");
  await page.keyboard.press("1");
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "40");
});

test("seventeen kinds fold into class stacks that unfold in place", async ({
  page,
}) => {
  const kinds = [0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 24];
  const units: Spawn[] = kinds.flatMap((kind, k) =>
    [0, 1].map((i) => ({
      id: 100 + k * 2 + i,
      x: 8182 + (k % 6) * 1.5,
      y: 8198 + Math.floor(k / 6) * 1.5 + i * 0.6,
      kind,
    })),
  );
  await army(page, units);
  await boxSelect(page, 34);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "34");
  const classes = page.locator(".army-class");
  await expect(classes).toHaveCount(6);
  await expect(stacks(page)).toHaveCount(0);
  const folded = await classes.evaluateAll((nodes) =>
    nodes.map((node) => Number(node.getAttribute("data-count"))),
  );
  expect(folded.reduce((a, b) => a + b, 0)).toBe(34);
  // Overview: the class label shows under the stack.
  await expect(classes.first().locator(".stack-label")).toBeVisible();

  await page.getByRole("tab", { name: "Details" }).click();
  await expect(classes.nth(1).locator(".stack-types")).toContainText("types");
  await classes.nth(1).click();
  await expect(classes.nth(1)).toHaveAttribute("aria-expanded", "true");
  await expect(stacks(page).first()).toBeVisible();
  const members = await stacks(page).count();
  expect(members).toBeGreaterThan(1);
  await classes.nth(1).click();
  await expect(stacks(page)).toHaveCount(0);
});
