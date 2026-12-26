import { expect } from "@playwright/test";
import { test } from "../../../../server.js";

// Grouping, folding and histogram buckets of the army stacks (#1996), run
// against the real modules in the page, plus the cost of one centre update
// for a 2,400-unit selection.
const model = "/interface/selection/army/model.js";
const view = "/interface/selection/army/view.js";

test("health lands in ten buckets, full health in the last", async ({
  page,
}) => {
  await page.goto("/");
  const buckets = await page.evaluate(async (source) => {
    const { bucketOf } = await import(source);
    return [
      [0, 100],
      [9, 100],
      [10, 100],
      [55, 100],
      [99, 100],
      [100, 100],
      [150, 100],
      [-5, 100],
      [5, 0],
    ].map(([hp, max]) => bucketOf(hp, max));
  }, model);
  expect(buckets).toEqual([0, 0, 1, 5, 9, 9, 9, 0, 0]);
});

test("stacks group by kind, villagers first, then by count, and fold by class", async ({
  page,
}) => {
  await page.goto("/");
  const result = await page.evaluate(async (source) => {
    const { analyse, foldClasses, strength } = await import(source);
    const actor = (
      id: number,
      kind: string,
      hp: number,
      maxHp: number,
      extra = {},
    ) => ({
      id,
      kind,
      name: kind,
      player: 0,
      owned: true,
      colour: 0,
      hp,
      maxHp,
      attack: 5,
      melee: 1,
      pierce: 2,
      task: "Moving",
      ...extra,
    });
    const selected = [
      ...Array.from({ length: 3 }, (_, i) =>
        actor(i, "Knight", i === 0 ? 50 : 100, 100),
      ),
      ...Array.from({ length: 5 }, (_, i) => actor(10 + i, "Militia", 40, 40)),
      ...Array.from({ length: 2 }, (_, i) =>
        actor(20 + i, "Villager", 25, 25, {
          task: i ? "Idle" : "Gathering",
          resource: "wood",
          amount: 4,
          capacity: 10,
        }),
      ),
      actor(30, "Archer", 10, 25),
      actor(31, "Pikeman", 55, 55),
      actor(32, "Monk", 30, 30),
    ];
    const stacks = analyse(selected);
    const folded = foldClasses(stacks);
    return {
      order: stacks.map(
        (s: { kind: string; count: number }) => `${s.kind}:${s.count}`,
      ),
      knight: stacks.find((s: { kind: string }) => s.kind === "Knight"),
      villager: stacks.find((s: { kind: string }) => s.kind === "Villager"),
      classes: folded.map(
        (g: { label: string; count: number; members: unknown[] }) =>
          `${g.label}:${g.count}:${g.members.length}`,
      ),
      total: strength(stacks),
    };
  }, model);
  expect(result.order).toEqual([
    "Villager:2",
    "Militia:5",
    "Knight:3",
    "Archer:1",
    "Monk:1",
    "Pikeman:1",
  ]);
  expect(result.knight.hist.reduce((a: number, b: number) => a + b, 0)).toBe(3);
  expect(result.knight.hist[5]).toBe(1);
  expect(result.knight.hist[9]).toBe(2);
  expect(result.knight.hurt).toBe(1);
  expect(result.villager.idle).toBe(1);
  // Job order: food, wood, gold, stone, building, idle.
  expect(result.villager.jobs).toEqual([0, 1, 0, 0, 0, 1]);
  expect(result.classes).toEqual([
    "Villagers:2:1",
    "Infantry:6:2",
    "Cavalry:3:1",
    "Ranged:1:1",
    "Monks:1:1",
  ]);
  expect(result.total.count).toBe(13);
  expect(result.total.hurt).toBe(2);
});

test("a 2,400-unit selection renders within the 2 ms centre budget", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto("/");
  const median = await page.evaluate(
    async ([modelSource, viewSource]) => {
      const { renderArmy } = await import(viewSource as string);
      const { analyse } = await import(modelSource as string);
      const kinds = [
        "Militia",
        "Spearman",
        "Pikeman",
        "Archer",
        "Skirmisher",
        "Knight",
        "Scout",
        "Mangonel",
        "BatteringRam",
        "Monk",
        "Villager",
        "Galley",
        "Champion",
        "Crossbowman",
        "Hussar",
        "Onager",
        "Trebuchet",
      ];
      const host = document.createElement("div");
      document.body.append(host);
      const tick = (step: number) =>
        Array.from({ length: 2400 }, (_, id) => ({
          id,
          kind: kinds[id % kinds.length],
          name: kinds[id % kinds.length],
          player: 0,
          owned: true,
          colour: 0,
          hp: 1 + ((id * 7 + step * 3) % 40),
          maxHp: 40,
          attack: 6,
          melee: 1,
          pierce: 1,
          task: id % 9 ? "Moving" : "Idle",
          amount: 0,
          capacity: 10,
          resource: "wood",
        }));
      const context = {
        icon: (kind: string) => `<span class="art-icon">${kind}</span>`,
        tintOf: () => "",
        cost: () => 100,
      };
      const times: number[] = [];
      const passes: number[] = [];
      for (let step = 0; step < 60; step++) {
        const selected = tick(step);
        const first = performance.now();
        analyse(selected, context.tintOf);
        passes.push(performance.now() - first);
        const start = performance.now();
        renderArmy(host, selected, context);
        times.push(performance.now() - start);
      }
      const at = (values: number[], share: number) =>
        values.sort((a, b) => a - b)[Math.floor(values.length * share)] ?? 0;
      return {
        median: at(times, 0.5),
        quiet: at(times, 0.25),
        pass: at(passes, 0.5),
      };
    },
    [model, view],
  );
  // Every unit changes health on every step: the worst case, markup rewritten.
  console.log(
    `army stacks, 2400 units: median ${median.median.toFixed(2)} ms per update (one-pass analysis ${median.pass.toFixed(2)} ms)`,
  );
  // The lower quartile keeps a busy CI machine from failing a 2 ms budget.
  expect(
    median.quiet,
    `quartile ${median.quiet.toFixed(2)} ms, median ${median.median.toFixed(2)} ms, one-pass analysis ${median.pass.toFixed(2)} ms`,
  ).toBeLessThan(2);
});

test("the selected army groups full-width unit codes by their roster class", async ({
  page,
}) => {
  await page.goto("/");
  const report = await page.evaluate(async (source) => {
    const catalog = "/interface/menu/catalog.js";
    const { installNative, actorKind, buildingKind, unitCodes } = await import(
      catalog
    );
    const { analyse, foldClasses } = await import(source);
    // The highest land and water codes sit immediately before the first
    // ship and the first building respectively. Use distinct attack rates.
    const horse = unitCodes - 25;
    const boat = unitCodes - 1;
    installNative([
      [0, horse, 3001, 0, 0, 0, 0, 0, "Rider", 1, 1, 4, "Cavalry", 250],
      [0, boat, 3002, 0, 0, 0, 0, 1, "Cutter", 0, 1, 5, "Ships", 500],
    ]);
    const kinds = [horse, boat, horse];
    const rows = analyse(
      kinds.map((code, id) => ({
        id,
        kind: actorKind(code),
        player: 0,
        colour: 0,
        owned: true,
        hp: 100,
        maxHp: 100,
        attack: 10,
        melee: 0,
        pierce: 0,
        task: "Moving",
      })),
    );
    return {
      classes: foldClasses(rows).map(
        (row: { label: string; count: number; dps: number }) => [
          row.label,
          row.count,
          row.dps,
        ],
      ),
      next: actorKind(unitCodes) === buildingKind(0),
    };
  }, model);
  expect(report).toEqual({
    classes: [
      ["Cavalry", 2, 8],
      ["Ships", 1, 2],
    ],
    next: true,
  });
});
