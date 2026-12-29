import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test("private effects unlock on click and follow the selected actor", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  const file = (letter: string) => `sound-${letter.repeat(32)}.wav`;
  const select = file("a");
  const order = file("b");
  const click = file("c");
  const list = `sounds-${"d".repeat(32)}.json`;
  const food = {
    page: "fixture-color.png",
    x: 0,
    y: 0,
    width: 16,
    height: 16,
    page_width: 2048,
    page_height: 2048,
  };
  await page.route("**/asset-pack/interface.json", (route) =>
    route.fulfill({ json: { sounds: list, resources: { food } } }),
  );
  // The Town Center answers by its DE number, orders by name.
  await page.route(`**/asset-pack/${list}`, (route) =>
    route.fulfill({
      json: {
        clips: [
          [select, 0.5, 0.1],
          [order, 1, 0.1],
          [click, 1, 0.1],
        ],
        sets: [{ Britons: [0] }, [1], [2]],
        cues: { order: 1, "click-resume": 2 },
        units: { 109: [null, 0, null, null, null, null, null] },
      },
    }),
  );
  const requests: string[] = [];
  await page.route("**/asset-pack/sound-*.wav", (route) => {
    requests.push(route.request().url());
    const wave = Buffer.alloc(1644);
    wave.write("RIFF");
    wave.writeUInt32LE(1636, 4);
    wave.write("WAVEfmt ", 8);
    wave.writeUInt32LE(16, 16);
    wave.writeUInt16LE(1, 20);
    wave.writeUInt16LE(1, 22);
    wave.writeUInt32LE(8000, 24);
    wave.writeUInt32LE(16000, 28);
    wave.writeUInt16LE(2, 32);
    wave.writeUInt16LE(16, 34);
    wave.write("data", 36);
    wave.writeUInt32LE(1600, 40);
    return route.fulfill({ contentType: "audio/wav", body: wave });
  });
  await page.addInitScript(() => {
    const start = AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start = function (...args) {
      document.body.dataset["started"] = String(this.buffer?.duration);
      start.apply(this, args);
    };
  });
  expect(
    (await request.post("/maps/reset?scenario=feudal-economy")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=128&y=128&zoom=.8");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#sound-toggle")).toBeEnabled();
  await expect(page.locator("html")).toHaveAttribute(
    "data-interface-art",
    "icons",
  );
  await freshHud(page);
  expect(requests).toHaveLength(0);
  await page.locator("#menu-toggle").click();
  await page.locator("#sound-toggle").click();
  await expect(page.getByRole("slider", { name: "Replies" })).toBeVisible();
  await page.locator("#resume-game").click();
  await page.keyboard.press("Escape");
  await freshHud(page);
  await page.keyboard.press("h");
  await expect(page.locator("body")).toHaveAttribute("data-started", /^0\.1/);
  expect(requests.some((url) => url.endsWith(select))).toBe(true);
  expect(requests.some((url) => url.endsWith(click))).toBe(true);
  const before = requests.length;
  // Fallback renderers clone the canvas, which drops node listeners.
  await page.locator("#scene").evaluate((original) => {
    const copy = original.cloneNode() as HTMLCanvasElement;
    original.replaceWith(copy);
    try {
      copy.dispatchEvent(
        new PointerEvent("pointerdown", { button: 2, bubbles: true }),
      );
    } finally {
      copy.replaceWith(original);
    }
  });
  await expect.poll(() => requests.length).toBe(before + 1);
  expect(requests.at(-1)).toContain(order);
});

test("idle buildings are silent and losses never introduce a speaker", async ({
  page,
}) => {
  await gameAssets(page, true);
  await page.goto("/?skipIntro=1&menu=1");
  const actual = await page.evaluate(async (path) => {
    const { nearest, addedMember } = (await import(path)) as {
      nearest(
        actors: object[],
        width: number,
        height: number,
        zoom: number,
      ): { kind: string }[];
      addedMember(before: object[], after: object[]): boolean;
    };
    const town = {
      kind: "TownCenter",
      task: "Attacking",
      hp: 10,
      x: 50,
      y: 80,
    };
    const archer = { ...town, kind: "Archer", x: 70 };
    const army = [{ id: 1 }, { id: 2 }, { id: 3 }];
    return {
      peace: nearest([town], 100, 100, 1),
      battle: nearest([town, archer], 100, 100, 1).map((a) => a.kind),
      far: nearest([archer], 100, 100, 0.1),
      losses: addedMember(army, army.slice(1)),
      reinforcement: addedMember(army, [{ id: 4 }]),
    };
  }, "/interface/sound/events.js");
  expect(actual).toEqual({
    peace: [],
    battle: ["Archer"],
    far: [],
    losses: false,
    reinforcement: true,
  });
});

test("civilisation, job, collapse and buttons choose their own sound", async ({
  page,
}) => {
  await gameAssets(page, true);
  await page.goto("/?skipIntro=1&menu=1");
  const actual = await page.evaluate(async () => {
    type Key = string | [number, number];
    type Building = {
      id: number;
      kind: string;
      hp: number;
      maxHp: number;
      x: number;
      y: number;
    };
    const [mixer, events, buttons] = await Promise.all(
      ["mixer", "events", "buttons"].map(
        (name) => import(`/interface/sound/${name}.js`),
      ),
    );
    const { choose } = mixer as {
      choose(
        list: object,
        keys: Key[],
        civ?: string,
      ): { clips: number[] } | undefined;
    };
    type Queue = {
      id: number;
      elapsed: number;
      total: number;
      entries: number[][];
    };
    const { nearest, orderRows, fell, finished } = events as {
      finished(
        before: Queue,
        next: Queue | null,
        building: number,
      ): string | undefined;
      nearest(
        actors: object[],
        width: number,
        height: number,
        zoom: number,
        known?: Set<number>,
        blows?: Map<string, number>,
      ): { key: string; kind: string; rows: Key[] }[];
      orderRows(kind: string, target: string): Key[];
      fell(
        before: Map<number, Building>,
        actors: Building[],
        width: number,
        height: number,
      ): { gone?: Building; now: Map<number, Building> };
    };
    const { buttonCues } = buttons as {
      buttonCues(button: HTMLButtonElement): string[];
    };
    const list = {
      sets: [{ Britons: [0], Franks: [1] }, [2]],
      cues: { battle: 1 },
      units: { 4: [null, 0], "4:Persians": [null, 1] },
    };
    const clip = (key: Key, civ?: string) => choose(list, [key], civ)?.clips[0];
    const dying = {
      id: 7,
      kind: "Archer",
      task: "Dying",
      hp: 0,
      x: 50,
      y: 80,
    };
    const chopper = {
      ...dying,
      kind: "Villager",
      task: "Gathering",
      hp: 25,
      load: ["wood", 3],
    };
    const house = { id: 1, kind: "House", hp: 10, maxHp: 900, x: 40, y: 90 };
    const mill = { ...house, id: 2, kind: "Mill", hp: 900 };
    // A sample earlier the house was whole; the foundation never was.
    const first = [{ ...house, hp: 900 }, mill];
    const hurt = fell(new Map(), first, 100, 200).now;
    const before = fell(hurt, [house, mill], 100, 200).now;
    const site = fell(new Map(), [house, mill], 100, 200).now;
    const head = [1, 0, 0, 20];
    const later = [2, 0, 0, 20];
    const queue = { id: 5, elapsed: 19, total: 20, entries: [head, later] };
    const alone = { ...queue, entries: [head] };
    const fighter = { ...dying, kind: "Knight", task: "Attacking", hp: 9 };
    const fight = [fighter, { ...fighter, kind: "Archer", x: 10 }];
    const blows = new Map<string, number>();
    const button = document.createElement("button");
    button.id = "market-buy-wood";
    return {
      voices: [
        clip([4, 1], "Franks"),
        clip([4, 1], "Persians"),
        clip([4, 1]),
        clip("battle"),
        clip([9, 1]) ?? null,
      ],
      death: nearest([dying], 100, 200, 1).map((a) => a.key),
      heard: nearest([dying], 100, 200, 1, new Set([7])).length,
      turns: [1, 2, 3].map(() =>
        nearest(fight, 100, 200, 1, new Set(), blows).map((a) => [
          a.key,
          a.kind,
        ]),
      ),
      wood: nearest([chopper], 100, 200, 1)[0]?.rows[0],
      chop: orderRows("Villager", "chop")[0],
      attack: orderRows("Archer", "attack")[0],
      walk: orderRows("Archer", "move")[0],
      fallen: fell(before, [mill], 100, 200).gone?.kind,
      moved: fell(before, [{ ...mill, x: 90 }], 100, 200).gone ?? null,
      cancelled: fell(site, [mill], 100, 200).gone ?? null,
      trained: [
        finished(queue, { ...queue, elapsed: 0, entries: [later] }, 5),
        finished(alone, null, 5),
      ].map(Boolean),
      untrained: [
        finished(queue, alone, 5),
        finished({ ...alone, elapsed: 3 }, null, 5),
        finished(alone, null, 6),
      ].map(Boolean),
      button: buttonCues(button),
    };
  });
  expect(actual).toEqual({
    voices: [1, 2, 0, 2, null],
    death: ["death"],
    heard: 0,
    turns: ["Knight", "Archer", "Knight"].map((kind) => [["battle", kind]]),
    wood: [123, 6],
    chop: [123, 2],
    attack: [4, 2],
    walk: [4, 3],
    fallen: "House",
    moved: null,
    cancelled: null,
    trained: [true, true],
    untrained: [false, false, false],
    button: [
      "click-market-buy-wood",
      "click-market-buy",
      "click-market",
      "click",
    ],
  });
});
