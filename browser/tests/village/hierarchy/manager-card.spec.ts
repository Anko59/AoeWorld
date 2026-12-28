import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";

// #2023: one information card for the selected manager and the far-view hover.
const province = {
  province: 2,
  order: "focus food 100 wood 0 gold 0 stone 0",
  held: false,
  capacity: 2,
  stewards: 2,
  vassals: 1,
  income: [10, 0, 0, 0],
  towns: [
    {
      id: 11,
      x: 4,
      y: 5,
      complete: true,
      queueFree: true,
      training: false,
      seated: true,
      managed: 40,
      residents: 50,
      cap: 60,
      weights: [100, 0, 0, 0],
      wait: null,
    },
    {
      id: 12,
      x: 9,
      y: 5,
      complete: true,
      queueFree: true,
      training: false,
      seated: true,
      managed: 12,
      residents: 20,
      cap: 60,
      weights: null,
      wait: null,
    },
  ],
  vassal: {
    castle: 21,
    seated: true,
    training: false,
    queueFree: true,
    crew: 3,
    completed: 1,
    total: 4,
    next: null,
  },
};

const page_html =
  '<section id="selection" data-view="overview"><div id="selection-content">' +
  '<div id="ranger-panel"><p id="ranger-status"></p><p id="ranger-chain"></p>' +
  '<p id="ranger-order"></p><p id="ranger-report"></p></div></div></section>' +
  '<div id="layer"><button id="token" data-manager="Steward">token</button></div>';

type Mount = {
  reportGovernor(province: string, label: string): void;
  reportGeneral(values: number[]): void;
  reportManager(role: string, manager: unknown): void;
  initManagerHover(layer: Element | null): void;
};
type Scope = { mount: Mount; sent: number[][] };

async function fixture(page: Page) {
  await page.route("**/manager-card-fixture", (route) =>
    route.fulfill({ contentType: "text/html", body: page_html }),
  );
  await page.goto("/manager-card-fixture");
  await page.addStyleTag({ url: "/interface/hierarchy/card.css" });
  await page.evaluate(async () => {
    const source = "/interface/hierarchy/mount.js";
    const mount = await import(source);
    mount.initManagerCard();
    const scope = window as unknown as Scope;
    scope.mount = mount;
    scope.sent = [];
    Reflect.set(window, "aoeBuildings", {
      command: (...args: number[]) => scope.sent.push(args),
    });
  });
}

async function report(page: Page, name: keyof Mount, ...args: unknown[]) {
  await page.evaluate(
    ([call, values]) => {
      const mount = (window as unknown as Scope).mount;
      const run = Reflect.get(mount, call as string);
      return Reflect.apply(run, mount, values as unknown[]);
    },
    [name, args],
  );
}

test("a seated Governor shows the whole card without order buttons", async ({
  page,
}) => {
  await fixture(page);
  await report(page, "reportGovernor", JSON.stringify(province), "Report");
  // Overview stays the province board; the card shows in Details.
  await expect(page.locator("#manager-card")).toBeHidden();
  await page.evaluate(() =>
    document.getElementById("selection")?.setAttribute("data-view", "details"),
  );
  await expect(page.locator("#manager-card")).toBeVisible();
  const card = page.locator("#manager-card .manager-card");
  await expect(card.locator(".mc-title")).toHaveText("Governor of Province 2");
  // In the bottom panel the card lies on the panel's parchment: no cream box,
  // no second frame (#2280).
  const paint = await card.evaluate((node) => {
    const style = getComputedStyle(node);
    return [
      style.backgroundColor,
      style.borderImageSource,
      style.borderTopWidth,
    ];
  });
  expect(paint).toEqual(["rgba(0, 0, 0, 0)", "none", "0px"]);
  await expect(card.locator(".mc-role")).toContainText("Governor · seated");
  await expect(card.locator(".mc-area")).toContainText(
    "2 towns · 52 villagers · 2 Stewards · 1 Vassal · 2 districts",
  );
  await expect(card.locator(".mc-order")).toContainText("focus food 100");
  await expect(card.locator(".mc-chip")).toHaveText("from the King");
  await expect(card.locator(".mc-report")).toContainText("Report");
  await expect(card.locator(".mc-sub")).toHaveCount(3);
  // The portraits of the managers below, one Go and the way into the main order.
  await expect(card.locator("button")).toHaveCount(5);
  await expect(card.getByRole("button", { name: "Go" })).toHaveCount(1);
  await card.getByRole("button", { name: "Go" }).click();
  await card.locator(".mc-sub").nth(2).click();
  const sent = await page.evaluate(() => (window as unknown as Scope).sent);
  expect(sent).toEqual([
    [14, 0, 11],
    [14, 0, 21],
  ]);
  // A released province hides the card.
  await report(page, "reportGovernor", "", "");
  await expect(page.locator("#manager-card")).toBeHidden();
});

// #1977: the card, the selection name and the managers below it use the owner's civilisation
// titles; a civilisation that is unknown (or not loaded yet) keeps the generic role names.
for (const [civ, governor, steward] of [
  ["Britons", "Earl", "Reeve"],
  ["Franks", "Comte", "Reeve"],
  ["Byzantines", "Strategos", "Procurator"],
  ["Persians", "Satrap", "Wakil"],
  ["Japanese", "Daimyo", "Steward"],
  ["Mongols", "Noyan", "Darugha"],
  ["Atlanteans", "Governor", "Steward"],
]) {
  test(`the ${civ} card calls its Governor ${governor}`, async ({ page }) => {
    await fixture(page);
    await page.evaluate((name) => {
      Reflect.set(window, "aoeCivilisations", {
        viewerName: () => name,
        nameOf: () => name,
      });
    }, civ);
    await report(page, "reportGovernor", JSON.stringify(province), "Report");
    await page.evaluate(() =>
      document
        .getElementById("selection")
        ?.setAttribute("data-view", "details"),
    );
    const card = page.locator("#manager-card .manager-card");
    await expect(card.locator(".mc-title")).toHaveText(
      `${governor} of Province 2`,
    );
    // The role line keeps the generic role, so the function is always readable.
    await expect(card.locator(".mc-role")).toContainText("Governor · seated");
    await expect(card.locator(".mc-sub").first()).toHaveAttribute(
      "aria-label",
      new RegExp(`^${steward} · 40`),
    );
    const name = await page.evaluate(async (owner) => {
      const source = "/interface/hierarchy/civ-titles.js";
      const { titleOfPlayer } = await import(source);
      return titleOfPlayer("Governor", owner);
    }, 0);
    expect(name).toBe(governor);
  });
}

test("a General and a Steward fill the same card", async ({ page }) => {
  await fixture(page);
  const mix = [20, 20, 20, 20, 20];
  const counts = [90, 40, 30, 10, 10];
  const squads = [70, 0, 20, 1, 71, 1, 15, 0];
  const values = [7, 180, 1, 0, 0, ...mix, ...counts, 2, ...squads];
  await report(page, "reportGeneral", values);
  const card = page.locator("#manager-card .manager-card");
  await expect(card.locator(".mc-title")).toHaveText("General");
  await expect(card.locator(".mc-area")).toContainText(
    "2 squads · 180 soldiers",
  );
  await expect(card.locator(".mc-order")).toContainText("marching");
  await expect(card.locator(".mc-sub")).toHaveCount(2);
  // The General's card is a board (#2009): command line and squad tiles with ten pips.
  await expect(card.locator(".mc-chain li")).toHaveCount(3);
  await expect(card.locator(".mc-chain")).toContainText("180 soldiers");
  await expect(card.locator(".mc-tile")).toHaveCount(2);
  await expect(
    card.locator(".mc-tile").first().locator(".mc-pips .on"),
  ).toHaveCount(10);
  await report(page, "reportGeneral", []);
  const label =
    "Steward domain active · 38/60 villagers managed · 41 in territory · waiting: not enough food";
  await page.evaluate(async (text) => {
    const source = "/interface/hierarchy/sources.js";
    const { stewardManager } = await import(source);
    const scope = window as unknown as Scope;
    scope.mount.reportManager("Steward", stewardManager(text));
  }, label);
  await expect(card.locator(".mc-title")).toHaveText("Steward");
  await expect(card.locator(".mc-area")).toContainText(
    "38 villagers · limit 60",
  );
  await expect(card.locator(".mc-report")).toContainText("not enough food");
  // With its settings and crews the Steward's card is a board too (#2009).
  await page.evaluate(async (text) => {
    const source = "/interface/hierarchy/sources.js";
    const { stewardManager } = await import(source);
    const scope = window as unknown as Scope;
    const settings = [5, 40, 30, 20, 10, 60, 1];
    const crews = [3, 4, 20, 10, 5, 2, 1];
    scope.mount.reportManager("Steward", stewardManager(text, settings, crews));
  }, label);
  await expect(card.locator(".mc-chain li")).toHaveCount(4);
  await expect(card.locator(".mc-chain")).toContainText("Governor");
  await expect(card.locator(".mc-tile")).toHaveCount(5);
  await expect(card.locator(".mc-tile").first()).toContainText("Food20");
  await expect(card.locator(".mc-tile").first()).toContainText("40% wanted");
});

test("the far-view hover shows the compact card", async ({ page }) => {
  await fixture(page);
  await page.evaluate(async () => {
    const source = "/interface/hierarchy/sources.js";
    const { stewardTokenManager } = await import(source);
    const token = document.getElementById("token") as HTMLElement;
    const row = [5, 9, 0, 0, 0, 38, 41, 2, 20, 10, 5, 3, 2];
    Reflect.set(token, "managerData", stewardTokenManager(row));
    const scope = window as unknown as Scope;
    scope.mount.initManagerHover(token.parentElement);
  });
  await page.locator("#token").hover();
  const card = page.locator("#manager-hover .manager-card");
  await expect(card).toHaveAttribute("data-size", "compact");
  await expect(card.locator(".mc-title")).toHaveText("Steward");
  await expect(card.locator(".mc-area")).toContainText(
    "41 residents · 38 villagers",
  );
  await expect(card.locator(".mc-report")).toContainText("At capacity");
  await expect(card.locator(".mc-go, .mc-sub")).toHaveCount(0);
  await expect(card.locator(".portrait-badge")).toHaveCount(0);
});

test("a crew hero shows its chain, order and report once, in the card", async ({
  page,
}) => {
  await fixture(page);
  await page.evaluate(async () => {
    const source = "/interface/menu/manager.js";
    const { crewStatus } = await import(source);
    crewStatus(
      "ranger",
      "Ranger",
      "Scout",
      "sweeping · 4 scouts · 2 camps found · sweep",
      false,
    );
  });
  await expect(page.locator("#manager-card .manager-card")).toHaveCount(1);
  await expect(page.locator("#manager-card .mc-title")).toHaveText("Ranger");
  for (const field of ["chain", "order", "report"]) {
    await expect(page.locator(`#ranger-${field}`)).toBeHidden();
  }
  // Details keeps the identity column, and the older lines show the hero's state there.
  await page
    .locator("#selection")
    .evaluate((node) => node.setAttribute("data-view", "details"));
  await expect(page.locator("#ranger-order")).toBeVisible();
  await expect(page.locator("#ranger-report")).toBeVisible();
});

type Order = { id: string; key: string; order: unknown; disabled?: boolean };
type Roles = {
  reportRole(role: string, value: unknown): void;
  roleCommands(
    card: unknown,
    commands: unknown[],
    page: string,
    view: unknown,
  ): Order[];
};

test("a selected manager's orders take the command grid", async ({ page }) => {
  await fixture(page);
  const grids = await page.evaluate(async () => {
    const source = "/interface/menu/roles.js";
    const roles = (await import(source)) as unknown as Roles;
    const unit = (kind: string) => ({ kind, count: 1, owned: true });
    const unitCommands = [
      "move-units",
      "stop-units",
      "attack-move-units",
      "delete-units",
    ].map((id) => ({ id, key: "Q", cell: "Q", page: 0, order: [3, 0] }));
    const grid = (kind: string) =>
      roles
        .roleCommands(unit(kind), unitCommands, "closed", {})
        .map(({ id, key, order }) => [id, key, order]);
    const before = grid("General");
    roles.reportRole("General", { training: false });
    roles.reportRole("Abbot", {});
    return { before, general: grid("General"), abbot: grid("Abbot") };
  });
  // Until the General reports, the grid keeps the ordinary unit commands.
  expect(grids.before.map(([id]) => id)).toContain("attack-move-units");
  expect(grids.general).toEqual([
    ["general-march", "M", [3, 2]],
    ["general-attack", "A", [6, 0]],
    ["general-retreat", "R", [30, 0]],
    ["general-hold", "G", [3, 1]],
    ["general-recruit", "C", [9, 1]],
    ["general-only-move", "E", [8, 0]],
    ["delete-units", "Q", [3, 0]],
  ]);
  // A place order arms the map click (31), the others act at once (18).
  expect(grids.abbot.map(([id, , order]) => [id, order])).toEqual([
    ["abbot-attach-general", [31, 7]],
    ["abbot-attach-town", [31, 8]],
    ["abbot-collect-relics", [18, 9]],
    ["abbot-release", [18, 10]],
    ["move-units", [3, 0]],
    ["stop-units", [3, 0]],
    ["delete-units", [3, 0]],
  ]);
});

// #2025: herald slips, the chronicle and its bell, fed by scripted alerts.
const alerts_html =
  '<header id="top-bar"><nav></nav></header><div id="scene"></div>' +
  '<div id="bottom-panel" style="position:fixed;bottom:0;height:200px;width:100%"></div>';

const kinds = [
  ["ManagerAttacked", "Urgent", "General", "General Sovann is engaged"],
  ["ManagerKilled", "Urgent", "Abbot", "Retrain at a Monastery"],
  ["TownLost", "Urgent", null, "A Town Center fell"],
  ["ProvinceUngoverned", "Important", "Governor", "No Governor holds it"],
  ["OrderDone", "Report", "General", "The army arrived"],
  ["OrderRefused", "Report", "General", "No path to the place"],
  ["ManagerWaits", "Report", "Governor", "Not enough stone"],
] as const;

async function feedFixture(page: Page) {
  await page.route("**/alerts-fixture", (route) =>
    route.fulfill({ contentType: "text/html", body: alerts_html }),
  );
  await page.goto("/alerts-fixture");
  await page.addStyleTag({ url: "/interface/alerts/feed.css" });
  await page.evaluate(async () => {
    const source = "/interface/alerts/feed.js";
    const feed = await import(source);
    const gone: number[][] = [];
    Reflect.set(window, "gone", gone);
    feed.initAlerts((x: number, y: number) => gone.push([x, y]));
  });
}

async function alert(page: Page, id: number, ageMs = 0) {
  const [kind, urgency, role, text] =
    kinds[(id - 1) % kinds.length] ?? kinds[0];
  const value = {
    id,
    kind,
    urgency,
    tick: id,
    subject: null,
    role,
    place: { tile: { x: 10 * id, y: 20 }, province: null },
    text,
  };
  await page.evaluate(
    ([news, age]) =>
      (
        window as unknown as { aoeAlerts(a: unknown, b: number): void }
      ).aoeAlerts(news, age as number),
    [value, ageMs] as const,
  );
}

test("news shows as slips, the chronicle keeps everything and Go jumps", async ({
  page,
}) => {
  await feedFixture(page);
  await alert(page, 1, 60_000);
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  for (let id = 2; id <= 6; id++) await alert(page, id);
  await expect(page.locator("#alert-slips > div")).toHaveCount(3);
  await expect(page.locator(".alert-older")).toContainText("2 older");
  await expect(page.locator("#alert-bell b")).toHaveText("6");

  await page.locator('#alert-slips [data-alert="6"] .alert-go').click();
  await expect(page.locator('#alert-slips [data-alert="6"]')).toHaveCount(0);
  await expect(page.locator("#alert-bell b")).toHaveText("5");
  expect(await page.evaluate(() => Reflect.get(window, "gone"))).toEqual([
    [60.5, 20.5],
  ]);

  await page.keyboard.press("F10");
  await expect(page.locator("#chronicle li")).toHaveCount(6);
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  await expect(page.locator("#alert-bell b")).toBeHidden();
  await page.getByRole("button", { name: "Towns" }).click();
  await expect(page.locator("#chronicle li")).toHaveCount(2);
  await expect(page.locator("#chronicle li").first()).toContainText(
    "Province ungoverned",
  );
  await page.keyboard.press("F10");
  await expect(page.locator("#chronicle")).toBeHidden();
});

test("a report slip fades, then an urgent one, a new world starts over, the menu shows none", async ({
  page,
}) => {
  await page.clock.install();
  await feedFixture(page);
  await alert(page, 1);
  await alert(page, 5);
  await expect(page.locator("#alert-slips > div")).toHaveCount(2);
  await page.clock.runFor(25_000);
  await expect(page.locator("#alert-slips > div")).toHaveCount(1);
  await expect(page.locator("#alert-slips > div")).toHaveAttribute(
    "data-urgency",
    "Urgent",
  );
  // Nobody opened the chronicle: it goes by itself, and the bell still counts it.
  await page.clock.runFor(4_000);
  await expect(page.locator(".alert-leaving")).toHaveCount(1);
  await page.clock.runFor(2_000);
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  await expect(page.locator("#alert-bell b")).toHaveText("2");
  // The same log sent again changes nothing; another world starts with nothing.
  await alert(page, 1);
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  await page.evaluate(() =>
    (window as unknown as { aoeAlertsWorld(id: string): void }).aoeAlertsWorld(
      "another",
    ),
  );
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  await expect(page.locator("#alert-bell b")).toBeHidden();
  await alert(page, 1);
  await expect(page.locator("#alert-bell b")).toHaveText("1");
  await page.evaluate(() =>
    document.body.setAttribute("data-start-state", "menu"),
  );
  await expect(page.locator("#alert-slips")).toBeHidden();
});

test("a council seat is seated, training, queued or vacant", async ({
  page,
}) => {
  await fixture(page);
  const seats = await page.evaluate(async () => {
    const menu = "/interface/menu/catalog.js";
    const board = "/interface/hierarchy/seats.js";
    const { trainingKinds } = await import(menu);
    const { seatStates } = await import(board);
    const code = (kind: string) => trainingKinds.indexOf(kind) as number;
    const queue = {
      elapsed: 30,
      total: 120,
      entries: [
        [7, 0, code("Admiral"), 60],
        [8, 0, code("Spymaster"), 60],
      ],
    };
    return (
      seatStates([code("Marshal")], queue) as { seat: string; note: string }[]
    ).map(({ seat, note }) => `${seat}: ${note}`);
  });
  expect(seats).toEqual([
    "Chancellor: Vacant",
    "Marshal: Seated",
    "Admiral: Training 25%",
    "Spymaster: Queued",
    "HighChaplain: Vacant",
    "MasterOfCoin: Vacant",
  ]);
});
