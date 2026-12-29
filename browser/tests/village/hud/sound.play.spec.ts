import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { actors, select } from "../fixtures/actors.js";
import { freshHud } from "../fixtures/resources.js";

/** A silent WAV file of that many seconds. */
function wave(seconds: number) {
  const data = seconds * 16000;
  const file = Buffer.alloc(44 + data);
  file.write("RIFF");
  file.writeUInt32LE(36 + data, 4);
  file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16);
  file.writeUInt16LE(1, 20);
  file.writeUInt16LE(1, 22);
  file.writeUInt32LE(8000, 24);
  file.writeUInt32LE(16000, 28);
  file.writeUInt16LE(2, 32);
  file.writeUInt16LE(16, 34);
  file.write("data", 36);
  file.writeUInt32LE(data, 40);
  return file;
}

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
  await page.route(`**/asset-pack/${list}`, (route) =>
    route.fulfill({
      json: {
        clips: [
          [select, 0.5, 0.1],
          [order, 1, 0.1],
          [click, 1, 0.1],
        ],
        sets: [{ Britons: [0] }, [1], [2]],
        cues: { "select-TownCenter": 0, order: 1, "click-resume": 2 },
        units: {},
      },
    }),
  );
  const requests: string[] = [];
  await page.route("**/asset-pack/sound-*.wav", (route) => {
    requests.push(route.request().url());
    return route.fulfill({ contentType: "audio/wav", body: wave(0.1) });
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

test("a soldier and a building that fall on the server are heard once", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  const cry = `sound-${"e".repeat(32)}.wav`;
  const crash = `sound-${"f".repeat(32)}.wav`;
  const list = `sounds-${"f".repeat(32)}.json`;
  await page.route("**/asset-pack/interface.json", (route) =>
    route.fulfill({ json: { sounds: list } }),
  );
  await page.route(`**/asset-pack/${list}`, (route) =>
    route.fulfill({
      json: {
        clips: [
          [cry, 1, 0.2],
          [crash, 1, 0.4],
        ],
        sets: [[0], [1]],
        cues: { "death-Militia": 0, "collapse-Castle": 1 },
        units: {},
      },
    }),
  );
  for (const [clip, seconds] of [
    [cry, 0.2],
    [crash, 0.4],
  ] as const) {
    await page.route(`**/asset-pack/${clip}`, (route) =>
      route.fulfill({ contentType: "audio/wav", body: wave(seconds) }),
    );
  }
  await page.addInitScript(() => {
    const start = AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start = function (...args) {
      const heard = document.body.dataset["heard"] ?? "";
      const seconds = this.buffer?.duration.toFixed(1);
      document.body.dataset["heard"] = `${heard}${seconds} `;
      start.apply(this, args);
    };
  });
  // The player looks at the actors twice a second.
  const sample = async () => {
    const since = await page.evaluate(() => performance.now());
    await page.waitForFunction((at) => performance.now() > at + 600, since);
    await freshHud(page);
  };
  expect(
    (await request.post("/maps/reset?scenario=vassal-defense")).status(),
  ).toBe(204);
  await page.goto("/?play=1&skipIntro=1#x=97&y=95&zoom=.8");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#sound-toggle")).toBeEnabled();
  await expect
    .poll(async () => (await actors(page)).map((actor) => actor.kind))
    .toContain("Militia");
  const answer = page.waitForResponse(`**/asset-pack/${list}`);
  await select(page, "Militia");
  await answer;
  await expect
    .poll(async () => (await actors(page)).find((a) => a.selected)?.kind)
    .toBe("Militia");
  await sample();
  await expect(page.locator("body")).not.toHaveAttribute("data-heard", /./);
  await page.keyboard.press("Delete");
  const body = page.locator("body");
  await expect(body).toHaveAttribute("data-heard", "0.2 ");
  await sample();
  expect((await actors(page)).map((actor) => actor.task)).toContain("Dying");
  await expect(body).toHaveAttribute("data-heard", "0.2 ");
  // The Castle goes from whole to nothing in one update.
  await select(page, "Castle");
  await expect
    .poll(async () => (await actors(page)).find((a) => a.selected)?.kind)
    .toBe("Castle");
  await page.keyboard.press("Delete");
  await expect(body).toHaveAttribute("data-heard", "0.2 0.4 ");
  await sample();
  await expect(body).toHaveAttribute("data-heard", "0.2 0.4 ");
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

test("civilisation, job, battle and buttons choose their own sound", async ({
  page,
}) => {
  await gameAssets(page, true);
  await page.goto("/?skipIntro=1&menu=1");
  const actual = await page.evaluate(async () => {
    type Key = string | [number | string, number];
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
    const { nearest, orderRows, mayCry, finished } = events as {
      mayCry(blows: number, since: number, fighters: number): boolean;
      finished(
        before: Queue,
        next: Queue | null,
        building: number,
        dropped?: Map<string, number>,
        now?: number,
      ): string | undefined;
      nearest(
        actors: object[],
        width: number,
        height: number,
        zoom: number,
        living?: Set<number>,
        blows?: Map<string, number>,
      ): { key: string; kind: string; rows: Key[] }[];
      orderRows(kind: string, target: string): Key[];
    };
    const { buttonCues } = buttons as {
      buttonCues(button: HTMLButtonElement): string[];
    };
    const list = {
      sets: [{ Britons: [0], Franks: [1] }, [2]],
      cues: { battle: 1 },
      units: { guard: [null, 0], "guard:Persians": [null, 1] },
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
        clip(["guard", 1], "Franks"),
        clip(["guard", 1], "Persians"),
        clip(["guard", 1]),
        clip("battle"),
        clip(["other", 1]) ?? null,
      ],
      death: nearest([dying], 100, 200, 1, new Set([7])).map((a) => a.key),
      scrolled: nearest([dying], 100, 200, 1).length,
      turns: [1, 2, 3].map(() =>
        nearest(fight, 100, 200, 1, new Set(), blows).map((a) => [
          a.key,
          a.kind,
        ]),
      ),
      wood: nearest([chopper], 100, 200, 1)[0]?.rows[0],
      chop: orderRows("Villager", "chop")[0],
      attack: orderRows("Archer", "attack")[0]?.[1],
      walk: orderRows("Archer", "move")[0]?.[1],
      cries: [
        mayCry(3, 0, 50),
        mayCry(2, 4000, 50),
        mayCry(0, 5000, 50),
        mayCry(0, 0, 8),
      ],
      trained: [
        finished(queue, { ...queue, elapsed: 0, entries: [later] }, 5),
        finished(alone, null, 5),
      ].map(Boolean),
      untrained: [
        finished(queue, alone, 5),
        finished({ ...alone, elapsed: 3 }, null, 5),
        finished(alone, null, 6),
        finished(alone, null, 5, new Map([["1,0", 100]]), 900),
      ].map(Boolean),
      button: buttonCues(button),
    };
  });
  expect(actual).toEqual({
    voices: [1, 2, 0, 2, null],
    death: ["death"],
    scrolled: 0,
    turns: ["Knight", "Archer", "Knight"].map((kind) => [["battle", kind]]),
    wood: ["Villager-wood", 6],
    chop: ["Villager-wood", 2],
    attack: 2,
    walk: 3,
    cries: [true, false, true, true],
    trained: [true, true],
    untrained: [false, false, false, false],
    button: [
      "click-market-buy-wood",
      "click-market-buy",
      "click-market",
      "click",
    ],
  });
});

test("a death and a falling building keep no blow from its place", async ({
  page,
}) => {
  await gameAssets(page, true);
  const clip = `sound-${"a".repeat(32)}.wav`;
  const list = `sounds-${"b".repeat(32)}.json`;
  const names = ["blow", "shot", "hammer", "cry", "scream", "crash", "bang"];
  await page.route(`**/asset-pack/${list}`, (route) =>
    route.fulfill({
      json: {
        clips: names.map(() => [clip, 1, 4]),
        sets: names.map((_, at) => [at]),
        cues: Object.fromEntries(names.map((name, at) => [name, at])),
        units: {},
      },
    }),
  );
  await page.route(`**/asset-pack/${clip}`, (route) =>
    route.fulfill({ contentType: "audio/wav", body: wave(4) }),
  );
  await page.goto("/?skipIntro=1&menu=1");
  const path = "/interface/sound/mixer.js";
  await page.evaluate(
    async ([path, list]) => {
      const { installSounds } = (await import(path)) as {
        installSounds(name: string): void;
      };
      installSounds(list);
    },
    [path, list] as const,
  );
  const answer = page.waitForResponse(`**/asset-pack/${list}`);
  await page.mouse.click(2, 2);
  await answer;
  const played = await page.evaluate(async (path) => {
    const { cue, answers } = (await import(path)) as {
      answers(keys: string[]): boolean;
      cue(
        bus: string,
        keys: string[],
        cooldown: number,
        options?: { place?: string },
      ): Promise<true | undefined>;
    };
    while (!answers(["blow"])) await new Promise((next) => setTimeout(next));
    const heard: string[] = [];
    for (const [name, place] of [
      ["cry", "death"],
      ["scream", "death"],
      ["blow", undefined],
      ["shot", undefined],
      ["hammer", undefined],
      ["crash", "collapse"],
      ["bang", "collapse"],
    ] as const) {
      if (await cue("World", [name], 0, place ? { place } : {}))
        heard.push(name);
    }
    return heard;
  }, path);
  expect(played).toEqual(["cry", "blow", "shot", "crash", "bang"]);
});

test("the last realm that stands hears the victory", async ({ page }) => {
  await gameAssets(page, true);
  await page.goto("/?skipIntro=1&menu=1");
  const actual = await page.evaluate(async (path) => {
    const { tidings } = (await import(path)) as {
      tidings(
        news: number[],
        lost: Set<number>,
        realms: number[],
        viewer: number | undefined,
      ): string | undefined;
    };
    const realms = [0, 1, 2];
    return [
      tidings([1], new Set([1]), realms, 0),
      tidings([2], new Set([1, 2]), realms, 0),
      tidings([0], new Set([0, 1]), realms, 0),
      tidings([2], new Set([0, 2]), realms, 0),
      tidings([], new Set([1, 2]), realms, 0) ?? null,
      tidings([2], new Set([1, 2]), realms, undefined),
    ];
  }, "/interface/diplomacy/scoreboard.js");
  expect(actual).toEqual([
    "player-out",
    "victory",
    "defeat",
    "player-out",
    null,
    "player-out",
  ]);
});
