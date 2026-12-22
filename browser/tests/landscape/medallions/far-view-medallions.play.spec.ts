import { expect } from "@playwright/test";
import { test } from "../../../server.js";

const MINE = 0x4191f5;
const THEIRS = 0xd24b3c;
const GENERAL = 23;
const MILITIA = 2;
const state = [8000, 8000, 500, 500, 1280, 720, 0.04, 1];
type Unit = [tag: number, x: number, y: number, owner: number, colour: number];
type Pick = {
  x: number;
  y: number;
  count: number;
  hostile?: boolean;
  medal?: number;
  pewter?: boolean;
};

// World tile that projects to backing pixel (sx, sy) with the state above.
const world = (sx: number, sy: number): [number, number] => {
  const a = (sx - 640) / 2.56;
  const b = (sy - 360) / 1.28;
  return [500 + (a + b) / 2, 500 + (b - a) / 2];
};
// An army of `men` soldiers at a screen spot; with a General when asked. The
// General is one of the men: his actor record carries his own unit kind.
const army = (
  sx: number,
  sy: number,
  men: number,
  colour: number,
  general: boolean,
): Unit[] => {
  const mine = colour === MINE;
  const [x, y] = world(sx, sy);
  const record = (kind: number): Unit => [
    (kind + 1) * 16 + (mine ? 8 : 0),
    x,
    y,
    mine ? 1 : 2,
    colour,
  ];
  return [
    ...Array.from({ length: general ? men - 1 : men }, () => record(MILITIA)),
    ...(general ? [record(GENERAL)] : []),
  ];
};

async function far(
  page: import("@playwright/test").Page,
  units: Unit[],
): Promise<() => Promise<Pick[]>> {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>`,
    }),
  );
  await page.goto("/landscape-test");
  await page.evaluate(
    async ({ frame, flat }) => {
      // @ts-expect-error Served browser module.
      const { initStrategic } = await import("/navigation/strategic.js");
      // @ts-expect-error Served browser module.
      const hero = await import("/navigation/landscape/heroes/medallion.js");
      await hero.medallionsReady;
      const s = initStrategic(
        {
          disabled: true,
          canvas: document.createElement("canvas"),
          revision: 0,
        },
        { records: () => flat, revision: () => 1 },
      );
      (window as unknown as { strategic: typeof s }).strategic = s;
      s.frame(frame);
    },
    { frame: state, flat: units.flat() },
  );
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-picks", /./);
  return async () =>
    JSON.parse((await canvas.getAttribute("data-picks")) ?? "[]") as Pick[];
}

test("the medallion size rule: tiers, a smaller pewter tier for other realms, the floor", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/landscape-test");
  const rule = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const m = await import("/navigation/landscape/heroes/medallion.js");
    const men = [1, 399, 400, 1499, 1500, 4999, 5000, 40000];
    return {
      mine: men.map((n) => m.medallionSize(n, true)),
      theirs: men.map((n) => m.medallionSize(n, false)),
      small: [28, 40, 41, 68].map((size) => m.isSmall(size)),
      ring: [28, 38, 52, 68].map((size) => m.ringWidth(size)),
      metal: [m.metalOf("general", true), m.metalOf("general", false)],
    };
  });
  expect(rule.mine).toEqual([28, 28, 38, 38, 52, 52, 68, 68]);
  expect(rule.theirs).toEqual([28, 28, 28, 28, 38, 38, 52, 52]);
  expect(rule.small).toEqual([true, true, false, false]);
  [3, 3.8, 5.2, 6.8].forEach((width, i) =>
    expect(rule.ring[i]).toBeCloseTo(width, 6),
  );
  expect(rule.metal).toEqual(["bronze", "pewter"]);
});

test("an army with a General is his medallion on the far view; the others keep portraits", async ({
  page,
}, testInfo) => {
  const picks = await far(page, [
    ...army(300, 200, 450, MINE, true),
    ...army(640, 200, 2000, MINE, true),
    ...army(980, 200, 450, THEIRS, true),
    ...army(300, 400, 450, MINE, false),
    ...army(640, 400, 450, THEIRS, false),
    ...army(980, 400, 6000, THEIRS, true),
  ]);
  const found = await picks();
  const at = (count: number, hostile: boolean) =>
    found.find((p) => p.count === count && !!p.hostile === hostile);
  // Yours: 450 men is the second tier, 2,000 the third.
  expect(at(450, false)).toBeDefined();
  expect(
    found
      .filter((p) => !p.hostile && p.medal)
      .map((p) => p.medal)
      .sort(),
  ).toEqual([38, 52]);
  // Other realms: pewter, one tier smaller, the first tier is the floor.
  const foreign = found.filter((p) => p.hostile && p.medal);
  expect(
    foreign.map((p) => [p.count, p.medal, p.pewter]).sort(),
    JSON.stringify(found),
  ).toEqual([
    [450, 28, true],
    [6000, 52, true],
  ]);
  // Without a General the portrait stays.
  const plain = found.filter((p) => !p.medal);
  expect(plain.map((p) => p.count).sort()).toEqual([450, 450]);
  await page.locator("#strategic-scene").screenshot({
    path: testInfo.outputPath("far-view-medallions.png"),
  });
});

test("a dead General keeps his banded medallion for a minute where he fell", async ({
  page,
}) => {
  await page.clock.install();
  await far(page, []);
  await page.evaluate(() => {
    (
      window as unknown as { strategic: { fallen(x: number, y: number): void } }
    ).strategic.fallen(500, 500);
  });
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-fallen", "1");
  await page.clock.fastForward(30_000);
  await expect(canvas).toHaveAttribute("data-fallen", "1");
  await page.clock.fastForward(31_000);
  await expect(canvas).toHaveAttribute("data-fallen", "0");
});

test("a portrait wears its role's tier, and tokens up to 40px use the small art", async ({
  page,
}) => {
  await page.goto("/dev/portraits.html?size=64");
  await expect(page.locator(".portrait")).toHaveCount(90);
  const rule = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const m = await import("/interface/hierarchy/medallion.js");
    return {
      tiers: [
        "Chancellor",
        "High Chaplain",
        "MasterOfCoin",
        "Governor",
        "Steward",
        "Pioneer",
      ].map((role) => m.tierOfRole(role)),
      hairlines: [40, 41].map(
        (size) =>
          m.medallion("General", size).querySelectorAll("circle").length,
      ),
    };
  });
  expect(rule.tiers).toEqual([
    "gold",
    "gold",
    "gold",
    "silver",
    "bronze",
    "bronze",
  ]);
  expect(rule.hairlines).toEqual([1, 2]);
});
