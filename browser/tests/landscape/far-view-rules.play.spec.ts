import { expect } from "@playwright/test";
import { test } from "../../server.js";

const BLOWS = 2 ** 20;

test("a fight needs enemies of different alliance networks, one of them trading blows", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async (BLOWS: number) => {
    const { findFights } = await import(
      "/navigation/landscape/fights.js" as string
    );
    const { countUnits } = await import(
      "/navigation/landscape/groups.js" as string
    );
    const squad = (owner: number, x: number, men: number, blows = false) =>
      Array.from({ length: men }, () => [
        16 | (blows ? BLOWS : 0),
        x,
        2500,
        owner,
        0xf54141,
      ]).flat();
    const sides = (
      records: number[],
      teamOf?: (owner: number) => number,
    ): number[][] =>
      findFights(countUnits(records), teamOf).map(
        (f: { sides: { count: number }[] }) => f.sides.map((s) => s.count),
      );
    // Owners 1 and 2 are allies (team 1); owner 3 is their enemy.
    const team = (owner: number) => (owner === 2 ? 1 : owner);
    return {
      standing: sides([...squad(1, 2500, 30), ...squad(2, 2510, 30)]),
      hitting: sides([...squad(1, 2500, 30), ...squad(2, 2510, 30, true)]),
      allies: sides(
        [...squad(1, 2500, 30, true), ...squad(2, 2510, 30, true)],
        team,
      ),
      ambush: sides(
        [
          ...squad(1, 2500, 30),
          ...squad(2, 2505, 25),
          ...squad(3, 2510, 20, true),
        ],
        team,
      ),
    };
  }, BLOWS);
  // Two realms standing close, nobody hitting: no badge.
  expect(read.standing).toEqual([]);
  expect(read.hitting).toEqual([[30, 30]]);
  // Two allied armies chilling, or even fighting alongside each other.
  expect(read.allies).toEqual([]);
  // The allies are one side of the fight, not two.
  expect(read.ambush).toEqual([[55, 20]]);
});

test("land past the exact span bound is drawn in coarse cells, every row of them", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const alpha = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 128;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Missing context");
    const layer = initHoldings();
    // One run on an 8-tile grid: it covers the 8 rows 16..23.
    layer.update([20, 16, 80, 0x4080ff], 8);
    layer.draw(ctx, () => ctx.setTransform(1, 0, 0, 1, 0, 0), 1, true, 2, 1);
    const at = (x: number, y: number) => ctx.getImageData(x, y, 1, 1).data[3];
    return { inside: [at(50, 17), at(50, 22)], outside: at(50, 40) };
  });
  expect(alpha.inside.every((a) => (a ?? 0) >= 8)).toBe(true);
  expect(alpha.outside).toBeLessThan(3);
});

test("realm names stand on their land, the strongest first and largest, only where they fit", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    const { createSpace } = await import(
      "/navigation/landscape/space.js" as string
    );
    const canvas = document.createElement("canvas");
    canvas.width = 1280;
    canvas.height = 720;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Missing context");
    const rows: number[] = [];
    const land = (
      x0: number,
      y0: number,
      x1: number,
      y1: number,
      c: number,
    ) => {
      for (let y = y0; y < y1; y++) rows.push(x0, y, x1, c);
    };
    land(100, 100, 400, 140, 0x4191f5);
    land(600, 300, 640, 340, 0xe0302a);
    land(900, 500, 904, 501, 0x40a040);
    const layer = initHoldings();
    layer.update(rows);
    const space = createSpace();
    space.clear(1280, 720);
    const named: [string, number][] = [];
    const fill = ctx.fillText.bind(ctx);
    ctx.fillText = (text, x, y) => {
      named.push([text, Number.parseFloat(ctx.font.replace(/^\D*/, ""))]);
      fill(text, x, y);
    };
    const who: Record<number, object> = {
      0x4191f5: { name: "Alpha", share: 1, star: true },
      0xe0302a: { name: "Bravo", share: 0.25, star: false },
      0x40a040: { name: "Charlie of the far northern marches", share: 0.1 },
    };
    const drawn = layer.labels(
      ctx,
      ([x, y]: number[]) => [x, y],
      1,
      0.5,
      space,
      (colour: number) => who[colour],
    );
    return { drawn, named };
  });
  expect(read.drawn).toBe(2);
  expect(read.named.map(([text]: [string, number]) => text)).toEqual([
    "★ ALPHA",
    "BRAVO",
  ]);
  expect(read.named[0]?.[1]).toBeGreaterThan(read.named[1]?.[1] ?? 99);
});

test("a large resource chart is counted in small steps, and shows only when it is whole", async ({
  page,
}) => {
  // 60,000 stands of five trees.
  const chart = Uint32Array.from(
    Array.from({ length: 60_000 }, (_, i) => [
      (1 | (5 << 3) | (((i % 250) * 8 + 4) << 10)) >>> 0,
      Math.floor(i / 250) * 8 + 4,
    ]).flat(),
  );
  await page.route("**/maps/large/resources", (route) =>
    route.fulfill({
      contentType: "application/octet-stream",
      body: Buffer.from(chart.buffer),
    }),
  );
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { initResources } = await import(
      "/navigation/landscape/resources.js" as string
    );
    // The work is measured by its uses of a table, a few for every node, from
    // one look at the clock or one frame to the next.
    let uses = 0;
    let longest = 0;
    const pause = () => {
      longest = Math.max(longest, uses);
      uses = 0;
    };
    type Call = (this: unknown, ...values: unknown[]) => unknown;
    for (const name of ["get", "set"]) {
      const real = Reflect.get(Map.prototype, name) as Call;
      Reflect.set(Map.prototype, name, function (this: unknown, ...values) {
        uses++;
        return real.apply(this, values);
      } satisfies Call);
    }
    // The tables made of arrays mix a key with it at every use.
    const mix = Math.imul;
    Math.imul = (a, b) => {
      uses++;
      return mix(a, b);
    };
    const clock = performance.now.bind(performance);
    performance.now = () => {
      pause();
      return clock();
    };
    const resources = initResources({ disabled: true, revision: 1 });
    const shown = () =>
      (resources.items(0.1) as { count: number }[]).reduce(
        (n, cell) => n + cell.count,
        0,
      );
    resources.world(2000, 2000);
    // Two mines the match placed are the picture until the chart is whole.
    resources.add([2, 100, 100, 2, 32, 2, 200, 200, 4, 32]);
    resources.map("large");
    const seen: number[] = [];
    let felled = false;
    for (let now = 0; seen.at(-1) !== 300_001 && now < 2_000; now++) {
      resources.refresh(now * 1_000);
      if (seen.at(-1) !== shown()) seen.push(shown());
      pause();
      await new Promise(requestAnimationFrame);
      pause();
      // The tree on tile (1, 1) falls while the chart is being counted.
      if (!felled && longest >= 1_000) {
        felled = true;
        resources.remove([(1 << 19) | 2, 0], false, false);
        seen.push(shown());
      }
    }
    return { seen: [...new Set(seen)], longest, felled };
  });
  expect(read.felled).toBe(true);
  expect(read.seen[0]).toBe(2);
  expect(read.seen.at(-1)).toBe(300_001);
  // Never a part of the chart; for a moment perhaps with the felled tree.
  expect([2, 300_002, 300_001]).toEqual(expect.arrayContaining(read.seen));
  // The largest step is 4,096 nodes, each with at most five uses of a table.
  expect(read.longest).toBeLessThanOrEqual(5 * 4_096);
});

test("resources on unexplored ground count only while the fog is off", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const seen = await page.evaluate(async () => {
    const { initResources } = await import(
      "/navigation/landscape/resources.js" as string
    );
    // The western half of the map is explored.
    let west = 0.5;
    const fog = {
      disabled: false,
      revision: 1,
      explored: (x: number) => x < west,
    };
    const resources = initResources(fog);
    resources.world(2000, 2000);
    resources.add([2, 100, 100, 2, 32, 2, 1900, 100, 4, 32]);
    const shown = () => {
      resources.refresh(0);
      return (resources.items(0.1) as unknown[]).length;
    };
    const counts = [shown()];
    for (const disabled of [true, false]) {
      fog.disabled = disabled;
      fog.revision++;
      counts.push(shown());
    }
    west = 1;
    fog.revision++;
    return [...counts, shown()];
  });
  expect(seen).toEqual([1, 2, 1, 2]);
});

type Town = { owner: number; size: number; tier: number };

test("towns and provinces follow the buildings that changed and leave the others alone", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { initSettlements } = await import(
      "/navigation/landscape/settlements.js" as string
    );
    const { groupBases } = await import(
      "/navigation/landscape/bases.js" as string
    );
    const { countBuildings, holders, holdersOf, tally } = await import(
      "/navigation/landscape/provinces/fills.js" as string
    );
    const layer = initSettlements(() => null);
    const grid = Uint32Array.from({ length: 256 }, (_, i) => 1 + (i % 16));
    const counts = countBuildings([], grid, 16, 1600);
    const count = (n: number) => (rows: Float64Array, at: number) =>
      tally(counts, rows, at, grid, 16, 1600, n);
    const provinces = { add: count(1), remove: count(-1) };
    const house = (id: number, x: number, owner: number, kind = 1) => [
      ...[id, x, 100, x + 2, 102, kind, owner * 99, owner === 1 ? 1 : 0],
      ...[-1, owner],
    ];
    const towns = (rows: number[][]) => {
      layer.update(rows.flat(), provinces);
      return layer.places() as Town[];
    };
    const said = (list: Town[]) =>
      list.map(({ owner, size }) => `${owner}:${size}`).join(" ");
    // Two towns of owner 1 with a gap, and one of owner 2 further out.
    const west = [1, 2, 3].map((id) => house(id, 100 + id * 4, 1));
    const east = [4, 5].map((id) => house(id, 124 + id * 4, 1));
    const rival = [6, 7].map((id) => house(id, 1000 + id * 4, 2));
    const first = towns([...west, ...east, ...rival]);
    const far = first.at(-1);
    const joined = towns([...west, ...east, ...rival, house(8, 121, 1)]);
    const kept = joined.at(-1) === far;
    const result = {
      apart: said(first),
      joined: said(joined),
      kept,
      split: "",
    };
    result.split = said(towns([...west, ...east, ...rival]));
    // After many changes the result is that of counting everything again.
    let seed = 7;
    const random = (n: number) => {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      return Math.floor((seed / 2147483648) * n);
    };
    const rows = [...west, ...east, ...rival];
    // A second layer only hears of the building that changed.
    const patched = initSettlements(() => null);
    patched.update(rows.flat());
    let differing = 0;
    const plain = (value: unknown) =>
      JSON.stringify(value, (key, v) =>
        key === "cells" ? undefined : v instanceof Map ? [...v].sort() : v,
      );
    for (let step = 0; step < 200; step++) {
      if (random(3) === 0) {
        const [gone] = rows.splice(random(rows.length), 1);
        patched.patch([], gone?.slice(0, 1) ?? []);
      } else {
        const built = house(100 + step, random(1590), 1 + random(3), random(5));
        rows.push(built);
        patched.patch(built, []);
      }
      const list = towns(rows),
        again = rows.flat(),
        mine = new Set([3]);
      if (plain(list) !== plain(groupBases(again))) differing++;
      if (plain(list) !== plain(patched.places())) differing++;
      if (
        plain(holdersOf(counts, mine)) !==
        plain(holders(again, grid, 16, 1600, mine))
      )
        differing++;
    }
    return { ...result, differing };
  });
  expect(read).toEqual({
    ...{ apart: "1:3 1:2 2:2", joined: "1:6 2:2", kept: true },
    ...{ split: "1:3 1:2 2:2", differing: 0 },
  });
});

test("a lane only opens the men around its view, and fights keep all theirs", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async (BLOWS: number) => {
    const { initUnits } = await import(
      "/navigation/landscape/groups.js" as string
    );
    const units = initUnits();
    const squad = (owner: number, x: number, men: number, tag = 16) =>
      Array.from({ length: men }, () => [tag, x, 50, owner, owner * 99]).flat();
    units.forces([900, 50, 3, 297, 4, 70, 0, 905, 50, 3, 297, 0, 8, 1]);
    units.update(
      [
        ...squad(1, 50, 30, 16 | 8),
        ...squad(2, 60, 20, 16 | BLOWS),
        ...squad(2, 60, 5, 18),
        ...squad(2, 400, 9),
      ],
      1,
      1000,
    );
    const men = (cells: { count: number }[]) =>
      cells.map(({ count }) => count).sort((a, b) => a - b);
    const near = (x: number) => x < 100;
    return {
      ...{ all: men(units.soldiers()), near: men(units.soldiers(near)) },
      ...{ workers: men(units.workers()), brawl: men(units.brawlers(24)) },
    };
  }, BLOWS);
  expect(read).toEqual({
    ...{ all: [9, 20, 30, 70], near: [20, 30] },
    ...{ workers: [5, 8], brawl: [20, 30] },
  });
});

test("a pan leaves every symbol on its ground, except where a building needs the place", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { initBoard } = await import(
      "/navigation/landscape/layout/board.js" as string
    );
    const groups = [100, 130, 400].map((x) => ({ x, y: 0, weight: 500 - x }));
    const lane = { revision: 1, groups: () => groups.map((g) => ({ ...g })) };
    const layer = {
      ...{ name: "armies", lane, version: 1 },
      box: () => ({ half: 20, above: 20, below: 20 }),
    };
    const board = initBoard();
    // Where each symbol is drawn on the map while the camera is at (cx, 0),
    // with buildings at these places of the map.
    const pan = (cx: number, buildings: number[][]) => {
      const left = cx - 640;
      const top = cx / 2 - 360;
      return board
        .layout(
          [layer],
          { ...{ cx, cy: 0, unit: 1, width: 1280, height: 720 } },
          buildings.map(([x = 0, y = 0]) => [
            ...[x - left - 10, y - top - 10, x - left + 10, y - top + 10],
          ]),
        )
        .map((s: { x: number; y: number }) => [
          ...[Math.round(s.x + left), Math.round(s.y + top)],
        ]);
    };
    const start = pan(200, [[900, 400]]);
    const same = pan(230, [[900, 400]]);
    const built = pan(230, [
      [900, 400],
      [400, 200],
    ]);
    // The next block of the plane brings a stronger army beside the first; the
    // ones already placed stay. New data places everything again.
    groups.unshift({ x: 115, y: 0, weight: 900 });
    lane.revision++;
    const crossed = pan(230, [[900, 400]]);
    lane.revision++;
    layer.version++;
    const fresh = pan(230, [[900, 400]]);
    // Without the building the one that made way returns to its ground.
    const aside = pan(230, [[115, 57]]);
    const back = pan(230, []);
    return { start, same, built, crossed, fresh, aside, back };
  });
  expect(read.same).toEqual(read.start);
  expect(read.start[2]).toEqual([400, 200]);
  expect(read.built.slice(0, 2)).toEqual(read.start.slice(0, 2));
  expect(read.built[2]).not.toEqual([400, 200]);
  expect(read.crossed.slice(1)).toEqual(read.built);
  expect(read.fresh[0]).toEqual([115, 58]);
  expect(read.fresh.slice(1)).not.toEqual(read.start);
  expect(read.aside[0]).not.toEqual([115, 58]);
  expect(read.back[0]).toEqual([115, 58]);
});

test("men are counted afresh although every count uses the same memory", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { initUnits, unitRule } = await import(
      "/navigation/landscape/groups.js" as string
    );
    const { groupItems } = await import(
      "/navigation/landscape/layout/group.js" as string
    );
    type Group = {
      side: number;
      count: number;
      shares: { owner: number; kinds: Map<number, number> | null }[];
    };
    const squad = (owner: number, x: number, count: number, kind: number) =>
      Array.from({ length: count }, () => [
        ...[(kind + 1) << 4, x, 50, owner, owner * 99],
      ]).flat();
    // A crowd first, so that the later, smaller counts find old men in memory.
    const crowd = Array.from({ length: 400 }, (_, i) =>
      squad(2 + (i % 3), 10 + i * 9, 3, i % 5),
    ).flat();
    const units = initUnits();
    const said = (groups: Group[]) =>
      groups.map(({ count, shares }) => [
        count,
        ...shares.map(({ owner, kinds }) => [owner, ...(kinds ?? [])]),
      ]);
    const look = (records: number[], revision: number): Group[] => {
      units.update(records, revision, revision * 1000);
      return groupItems(units.soldiers(), 96, 1, unitRule);
    };
    const men = look(crowd, 1).reduce((sum, { count }) => sum + count, 0);
    const mixed = look([...squad(2, 50, 4, 1), ...squad(2, 50, 3, 7)], 2);
    const before = said(mixed);
    const next = said(look([...squad(5, 50, 2, 3), ...squad(5, 50, 6, 4)], 3));
    // What the view still shows of the last count stays as it was.
    return { men, before, next, kept: said(mixed), none: look([], 4).length };
  });
  expect(read.men).toBe(1200);
  expect(read.before).toHaveLength(1);
  expect(read.before[0]?.[0]).toBe(7);
  expect(read.kept).toEqual(read.before);
  expect(read.next[0]?.[0]).toBe(8);
  expect((read.next[0]?.[1] as unknown[])[0]).toBe(5);
  expect(read.none).toBe(0);
});
