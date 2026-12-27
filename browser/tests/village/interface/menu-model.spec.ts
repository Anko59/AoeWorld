import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("fixed command pages preserve empty cells and reuse shortcuts across pages", async ({
  page,
}) => {
  await page.goto("/");
  const pages = await page.evaluate(async () => {
    const source = "/interface/menu/render.js";
    const { commandSlots } = await import(source);
    const commands = [
      { id: "research-masonry", page: 0, cell: "Q", key: "Q" },
      { id: "research-careening", page: 1, cell: "Q", key: "Q" },
      { id: "more-commands", page: 0, cell: "V", key: "V" },
      { id: "previous-commands", page: 1, cell: "V", key: "V" },
      { id: "delete-units", page: 1, cell: "B", key: "Delete" },
    ];
    return [undefined, 1, 2].map((page) => {
      const layout = commandSlots(commands, page);
      return {
        page: layout.page,
        slots: (layout.slots as ({ id: string } | undefined)[]).map(
          (command) => command?.id ?? null,
        ),
      };
    });
  });
  const empty = Array<null>(12).fill(null);
  const first = {
    page: 0,
    slots: ["research-masonry", ...empty, "more-commands", null],
  };
  const second = {
    page: 1,
    slots: [
      "research-careening",
      ...empty,
      "previous-commands",
      "delete-units",
    ],
  };
  expect(pages).toEqual([first, second, second]);
});

test("a full building card keeps its standard and native commands reachable", async ({
  page,
}) => {
  await page.goto("/");
  const pages = await page.evaluate(async () => {
    const catalogSource = "/interface/menu/catalog.js";
    const commandsSource = "/interface/menu/commands.js";
    const renderSource = "/interface/menu/render.js";
    const { buildingKinds, installNative } = await import(catalogSource);
    const { describeCommands } = await import(commandsSource);
    const { commandSlots } = await import(renderSource);
    installNative([
      [1, 28, 3000, 0, 50, 0, 0, 0, "Stockade"],
      [1, 29, 3001, 0, 50, 0, 0, 0, "Storehouse"],
    ]);
    const { buildSlots, gridKeys } = await import(
      "/interface/menu/layout.js" as string
    );
    const buildings = buildingKinds.map((kind: string) => ({
      age: 0,
      cell: gridKeys.indexOf(buildSlots.economy[kind]),
      buildable: !!buildSlots.economy[kind],
      cost: [],
    }));
    for (const code of [28, 29]) {
      buildings[code] = { age: 0, cell: code + 2, buildable: true, cost: [] };
    }
    const rules = { buildings };
    const commands = describeCommands(
      { villagers: true, commands: [] },
      {
        age: 0,
        build: buildings.map(() => 1),
      },
      {},
      rules,
      { page: "economy" },
    );
    return [0, 1].map((index) =>
      (
        commandSlots(commands, index).slots as ({ id: string } | undefined)[]
      ).flatMap((command) => (command ? [command.id] : [])),
    );
  });
  expect(pages[0]).toEqual(
    expect.arrayContaining(["more-commands", "close-build-menu"]),
  );
  expect(pages[1]).toEqual(
    expect.arrayContaining([
      "previous-commands",
      "build-native-building28",
      "build-native-building29",
    ]),
  );
  expect(pages.flat()).toContain("build-bridge");
  expect(new Set(pages.flat()).size).toBe(19);
});

test("stat seal reads a single enemy unit or building, never a group", async ({
  page,
}) => {
  await page.goto("/");
  const result = await page.evaluate(async () => {
    const source = "/interface/selection/stat-seal.js";
    const seal = (await import(source)) as {
      sealAxes: (actor: Record<string, unknown>) => { key: string }[];
      sealSubject: (card: Record<string, unknown>) => unknown;
    };
    const actor = { kind: "Militia", attack: 4 };
    return {
      enemyAxes: seal
        .sealAxes({ kind: "Villager", owned: false, maxHp: 40 })
        .map((axis) => axis.key),
      enemyUnit: seal.sealSubject({ type: "enemy", count: 1, first: actor }),
      enemyBuilding: seal.sealSubject({
        type: "enemy",
        count: 1,
        first: { kind: "Barracks" },
      }),
      enemyGroup: seal.sealSubject({ type: "enemy", count: 3, first: actor }),
      ownUnit: seal.sealSubject({ type: "unit", count: 1, first: actor }),
      ownGroup: seal.sealSubject({ type: "units", count: 1, first: actor }),
      empty: seal.sealSubject({ type: "empty", count: 0 }),
    };
  });
  expect(result).toEqual({
    enemyAxes: ["attack", "melee", "pierce", "range", "speed", "hp"],
    enemyUnit: { kind: "Militia", attack: 4 },
    enemyBuilding: { kind: "Barracks" },
    enemyGroup: null,
    ownUnit: { kind: "Militia", attack: 4 },
    ownGroup: null,
    empty: null,
  });
});

test("a training button says what the unit and a batch of five eat", async ({
  page,
}) => {
  await page.goto("/");
  const titles = await page.evaluate(async () => {
    const source = "/interface/menu/render.js";
    const { commandButtons } = (await import(source)) as {
      commandButtons: () => (
        entry: Record<string, unknown>,
      ) => HTMLButtonElement;
    };
    const draw = commandButtons();
    const train = { label: "Train Militia", cost: "50 food", key: "Q" };
    return [
      draw({ ...train, id: "a", eats: 2, batch: true }).title,
      draw({ ...train, id: "b", eats: 9 }).title,
      draw({ ...train, id: "c", eats: 0, batch: true }).title,
    ];
  });
  expect(titles).toEqual([
    "Train Militia · 50 food · eats 2 food a minute, five eat 10 · Q",
    "Train Militia · 50 food · eats 9 food a minute · Q",
    "Train Militia · 50 food · Q",
  ]);
});

test("a scout that can reach nothing unexplored says so on its card", async ({
  page,
}) => {
  await page.goto("/");
  const tasks = await page.evaluate(async () => {
    const source = "/interface/menu/commands.js";
    const { scoutTask } = (await import(source)) as {
      scoutTask: (
        card: Record<string, unknown>,
        state: Record<string, unknown>,
      ) => string;
    };
    const card = { type: "unit", task: "Idle" };
    return [
      scoutTask(card, { scoutsDone: 1 }),
      scoutTask(card, { scoutsDone: 0 }),
      scoutTask({ ...card, task: "Moving" }, { scoutsDone: 0, scoutsWait: 1 }),
      scoutTask({ type: "units", task: "" }, { scoutsDone: 1 }),
    ];
  });
  expect(tasks).toEqual([
    "No way to unexplored ground",
    "Idle",
    "Waits before it rides on",
    "",
  ]);
});

test("the scout button tells a scout that waits from one with nothing left", async ({
  page,
}) => {
  await page.goto("/");
  const titles = await page.evaluate(async () => {
    const source = "/interface/menu/commands.js";
    const { scoutTitle } = (await import(source)) as {
      scoutTitle: (state: Record<string, number>) => string;
    };
    const state = { scouts: 1, scouting: 1, scoutsDone: 0, scoutsWait: 0 };
    return [
      scoutTitle({ ...state, scouting: 0 }),
      scoutTitle(state),
      scoutTitle({ ...state, scoutsWait: 1 }),
      scoutTitle({ ...state, scoutsDone: 1 }),
      scoutTitle({ scouts: 5, scouting: 4, scoutsDone: 1, scoutsWait: 2 }),
    ];
  });
  expect(titles).toEqual([
    "Auto-scout",
    "Stop auto-scout",
    "Stop auto-scout · it waits before it rides on",
    "Stop auto-scout · nothing left to explore that it can reach",
    "Auto-scout · 2 of 4 waiting before riding on · nothing left to explore that 1 of 4 can reach",
  ]);
});

test("a trader's button and card say that it needs a friend", async ({
  page,
}) => {
  await page.goto("/");
  const words = await page.evaluate(async () => {
    const [commands, centre, catalog, alerts] = (await Promise.all(
      [
        "/interface/menu/commands.js",
        "/interface/selection/centre.js",
        "/interface/menu/catalog.js",
        "/interface/alerts/model.js",
      ].map((source) => import(source)),
    )) as [
      {
        describeCommands: (...args: unknown[]) => {
          id: string;
          reason?: string;
        }[];
      },
      { chipsFor: (...args: unknown[]) => { label: string }[] },
      { buildingKinds: string[] },
      {
        title: (alert: { kind: string }) => string;
        topic: (alert: { kind: string }) => string;
      },
    ];
    const cart = 35;
    const button = commands
      .describeCommands(
        { building: true, owned: true, commands: [] },
        {
          kind: catalog.buildingKinds.indexOf("Market"),
          progress: 1000,
          training: [cart, 1, 0],
          researchAvailability: [],
          reseed: null,
        },
        {},
        { units: { [cart]: { cost: [0, 100, 50, 0] } } },
        {},
      )
      .find((entry) => entry.id.startsWith("train-"));
    const card = { type: "unit", task: "Idle" };
    const scene = { dataset: {} };
    const actor = { owned: true, kind: "TradeCart", task: "Idle", amount: 0 };
    const chips = (change: object) =>
      centre
        .chipsFor(card, scene, [{ ...actor, ...change }])
        .map((chip) => chip.label);
    const told = { kind: "TraderWaits" };
    return {
      told: [alerts.title(told), alerts.topic(told)],
      button: button?.reason,
      waits: chips({}),
      trades: chips({ task: "Moving", resource: "gold", amount: 20 }),
    };
  });
  expect(words.told).toEqual(["No trade partner", "towns"]);
  expect(words.button).toBe("earns gold only with a friend's Market");
  expect(words.waits).toContain("No trade: needs a route to a friend's Market");
  expect(words.trades).toContain("Trade route: 20 gold per trip");
  expect(words.trades.join()).not.toContain("friend");
});
