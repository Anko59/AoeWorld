import { expect, type Page } from "@playwright/test";
import { PNG } from "pngjs";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { completedJob, setup, skirmish } from "../skirmish.js";

test("compares the two chosen civilisations", async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("The E2E stack must supply a prepared map");
  const roster = [
    {
      id: 1,
      name: "Northlanders",
      era: "base",
      summary: "Infantry",
      emblem: "/civilisations/1/emblem",
    },
    {
      id: 2,
      name: "Riverfolk",
      era: "base",
      summary: "Naval",
      emblem: "/civilisations/2/emblem",
    },
  ] as const;
  const pixel = new PNG({ width: 1, height: 1 });
  pixel.data.set([0, 0, 0, 255]);
  const emblem = PNG.sync.write(pixel);
  await page.route("**/civilisations/*/emblem", (route) =>
    route.fulfill({ contentType: "image/png", body: emblem }),
  );
  const rosterPath = "**/civilisations";
  await page.route(rosterPath, (route) => route.fulfill({ json: roster }));
  for (const civ of roster) {
    await page.route(`**/civilisations/${civ.id}`, (route) =>
      route.fulfill({
        json: {
          ...civ,
          description: "Team Bonus:\nFaster trade",
          tree: [
            {
              id: 4,
              name: "Field Archer",
              kind: "unit",
              available: civ.id === 1,
              age: 2,
            },
            {
              id: 7,
              name: "Navigation",
              kind: "tech",
              available: civ.id === 2,
              age: 3,
            },
          ],
        },
      }),
    );
  }
  await page.route(/\/civilisations\/match\/\d+$/, (route) =>
    route.fulfill({
      json: [
        {
          player: 0,
          civilisation: 1,
          name: roster[0].name,
          emblem: roster[0].emblem,
        },
        {
          player: 1,
          civilisation: 2,
          name: roster[1].name,
          emblem: roster[1].emblem,
        },
      ],
    }),
  );
  const server = await skirmish(page, [
    { phase: "opening_map" },
    { phase: "placing_villages" },
    { phase: "connecting_ai" },
    { phase: "ready" },
  ]);
  server.setOnPost(async (route) => {
    const headers = route.request().headers();
    const token = headers["x-aoeworld-controller-token"] ?? "";
    const activated = await page.request.post(`/maps/${hash}`, {
      headers: { "X-AoeWorld-Controller-Token": token },
    });
    expect(activated.ok()).toBeTruthy();
  });
  await completedJob(page, hash);
  await setup(page);
  await page.getByLabel("AI opponents").fill("1");
  const picker = page.getByRole("dialog", { name: "Choose civilisation" });
  await page.getByRole("button", { name: /Your civilisation/ }).click();
  await picker.getByRole("button", { name: /Northlanders/ }).click();
  const playerEmblem = page.locator("#start-emblem");
  await expect(playerEmblem).toHaveAttribute("src", roster[0].emblem);
  const transparent = "rgba(0, 0, 0, 0)";
  await expect(playerEmblem).not.toHaveCSS("background-color", transparent);
  await page.getByText("Opponent civilisations").click();
  const opponentChoice = page.getByRole("button", {
    name: /AI opponent 1 civilisation/,
  });
  await expect(opponentChoice).toContainText("Homeland");
  await opponentChoice.click();
  await picker.getByRole("button", { name: /Riverfolk/ }).click();
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect
    .poll(() => server.posted)
    .toEqual([{ map_hash: hash, opponents: 1, civilisations: [1, 2] }]);
  await expect(page.locator("#start-sequence")).toBeHidden({ timeout: 60_000 });

  await page.getByRole("button", { name: "Civilisation tech tree" }).click();
  const dialog = page.getByRole("dialog", { name: "Civilisation tech tree" });
  await expect(dialog.getByText("Field Archer", { exact: true })).toBeVisible();
  await dialog
    .getByText("Civilisation and team bonuses", { exact: true })
    .click();
  await expect(dialog.getByText("Team Bonus:", { exact: false })).toBeVisible();
  await dialog
    .getByText("Civilisation and team bonuses", { exact: true })
    .click();
  const comparisonChoice = dialog.getByLabel("Compare civilisation");
  await comparisonChoice.selectOption({ label: roster[1].name });
  const comparisonEmblem = dialog.locator(".civilisation-heading img");
  await expect(comparisonEmblem).toHaveAttribute("src", roster[1].emblem);
  await expect(dialog.getByText("Navigation", { exact: true })).toBeVisible();
  const cards = dialog.locator(".technology-tile");
  const archer = cards.filter({ hasText: "Field Archer" });
  await expect(archer).toContainText("Unavailable");
});

test("lists the whole roster as emblem cards and remembers choices by seat", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await gameAssets(page);
  await skirmish(page, []);
  const roster = [
    {
      id: 1,
      name: "Northlanders",
      era: "base",
      summary: "Infantry",
      emblem: "/civilisations/1/emblem",
    },
    {
      id: 2,
      name: "Riverfolk",
      era: "base",
      summary: "Naval",
      emblem: "/civilisations/2/emblem",
    },
    {
      id: 3,
      name: "Hillfolk",
      era: "antiquity",
      summary: "Cavalry",
      emblem: "/civilisations/3/emblem",
    },
  ];
  await page.route("**/civilisations", (route) =>
    route.fulfill({ json: roster }),
  );
  await page.route("**/civilisations/*/emblem", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="104" height="104"><rect width="104" height="104" fill="#946"/></svg>',
    }),
  );
  await setup(page);
  const player = page.getByRole("button", { name: /Your civilisation/ });
  await player.click();
  const picker = page.getByRole("dialog", { name: "Choose civilisation" });
  await expect(picker.locator("[data-civilisation-id]")).toHaveCount(
    roster.length + 1,
  );
  for (const civ of roster) {
    const card = picker.getByRole("button", { name: new RegExp(civ.name) });
    await expect(card).toContainText(civ.summary);
    await expect(card.locator("img")).toHaveAttribute("src", civ.emblem);
  }
  await picker.getByRole("button", { name: /Northlanders/ }).click();
  await expect(player).toContainText("Northlanders");
  await expect(player).toBeFocused();
  await page.getByLabel("AI opponents").fill("1");
  await page.getByText("Opponent civilisations", { exact: true }).click();
  const opponent = page.getByRole("button", {
    name: /AI opponent 1 civilisation/,
  });
  await opponent.click();
  const filter = picker.getByLabel("Search civilisations");
  await filter.fill("Hill");
  await expect(picker.locator("[data-civilisation-id]:visible")).toHaveCount(1);
  await picker.getByRole("button", { name: /Hillfolk/ }).click();
  await expect(opponent).toContainText("Hillfolk");
  await expect(player).toContainText("Homeland");
  await page.reload();
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await page.getByText("Opponent civilisations", { exact: true }).click();
  await expect(opponent).toContainText("Hillfolk");
});

const CODES = ["WEST", "ASIA", "NOMAD", "MEDI"];
const PIECES = [
  "topbar",
  "resource-panel",
  "menu-panel",
  "parchment",
  "stone",
  "table",
];
const art = (page: string) => ({
  page,
  x: 0,
  y: 0,
  width: 8,
  height: 8,
  page_width: 8,
  page_height: 8,
});
const roster = [
  ["Britons", 1],
  ["Japanese", 2],
  ["Mongols", 3],
  ["Byzantines", 4],
].map(([name, id]) => ({
  id,
  name,
  era: "base",
  summary: "Test",
  emblem: `/civilisations/${id}/emblem`,
}));
const families = {
  Britons: "WEST",
  Japanese: "ASIA",
  Mongols: "NOMAD",
  Byzantines: "MEDI",
};

async function stub(page: Page, withPack: boolean) {
  await gameAssets(page, true);
  await page.route("**/asset-pack/interface.json", (route) => {
    if (!withPack) return route.fulfill({ status: 404, body: "No pack" });
    const panels: Record<string, unknown> = {
      "plank-normal": art("theme.svg"),
      slip: art("theme.svg"),
      "stat-food": art("theme.svg"),
      "stat-gold": art("theme.svg"),
      "icon-menu": art("theme.svg"),
      "banner-blue": art("theme.svg"),
    };
    for (const code of CODES) {
      for (const piece of PIECES) panels[`${code}-${piece}`] = art("theme.svg");
      for (const age of ["dark", "feudal", "castle", "imperial"])
        for (const hover of ["", "-hover"])
          panels[`${code}-shield-${age}${hover}`] = art("theme.svg");
    }
    return route.fulfill({ json: { units: {}, panels, families } });
  });
  await page.route("**/asset-pack/theme.svg", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#a52"/></svg>',
    }),
  );
  await page.route("**/civilisations", (route) =>
    route.fulfill({ json: roster }),
  );
  await page.route("**/civilisations/*/emblem", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>',
    }),
  );
}

test("the chosen civilisation switches the whole interface family", async ({
  page,
}) => {
  await stub(page, true);
  await setup(page);
  const html = page.locator("html");
  const picker = page.getByRole("dialog", { name: "Choose civilisation" });
  for (const [name, code] of [
    ["Britons", "WEST"],
    ["Japanese", "ASIA"],
    ["Mongols", "NOMAD"],
  ] as [string, string][]) {
    await page.getByRole("button", { name: /Your civilisation/ }).click();
    await picker.getByRole("button", { name: new RegExp(name) }).click();
    await expect(html).toHaveAttribute("data-ui-family", code);
    for (const variable of ["--ui-topbar", "--ui-frame-stone", "--ui-shield"])
      await expect
        .poll(() =>
          html.evaluate((el, v) => el.style.getPropertyValue(v), variable),
        )
        .toContain("blob:");
  }
});

test("buttons become cream-lettered planks when the pack has them", async ({
  page,
}) => {
  await stub(page, true);
  await setup(page);
  const back = page.locator("#setup-back");
  await expect(back).toHaveCSS("background-image", /blob:/);
  await expect(back).toHaveCSS("color", "rgb(255, 246, 224)");
  await expect(back).not.toContainText(/[‹›⚔⚑✦▸]/);
  await expect(page.locator("#start-game")).not.toContainText(/[‹›]/);
  await expect(page.locator("#bottom-panel button").first()).not.toHaveCSS(
    "background-image",
    /blob:/,
  );
});

test("a tooltip with cost data is a slip with stat icons", async ({ page }) => {
  await stub(page, true);
  await setup(page);
  await page.evaluate(() => {
    const button = document.createElement("button");
    button.id = "tooltip-probe";
    button.title = "Train Knight · 60 food · 75 gold";
    button.dataset["tooltipCost"] = "food:60,gold:75";
    button.textContent = "Probe";
    button.style.cssText = "position:fixed;left:40px;top:300px;z-index:99";
    document.body.append(button);
  });
  await page.locator("#tooltip-probe").hover();
  const tip = page.locator("#button-tooltip");
  await expect(tip).toBeVisible();
  await expect(tip).toHaveCSS("background-image", /blob:/);
  await expect(tip.locator(".tt-icon")).toHaveCount(2);
  await expect(tip.locator(".tt-icon").first()).toHaveCSS(
    "background-image",
    /blob:/,
  );
  await expect(tip.locator(".tt-title")).toHaveText("Train Knight");
});

test("top bar buttons are round icons that keep their accessible names", async ({
  page,
}) => {
  await stub(page, true);
  await setup(page);
  const menu = page.getByRole("button", {
    name: "Menu",
    exact: true,
    includeHidden: true,
  });
  await expect(menu).toHaveCSS("background-image", /blob:/);
  await expect(menu).toHaveCSS("font-size", "0px");
  for (const name of ["Chat", "Diplomacy", "Objectives"])
    await expect(
      page.getByRole("button", { name, exact: true, includeHidden: true }),
    ).toHaveCount(1);
});

test("setup panels wear the family's stone and parchment and the DE banner", async ({
  page,
}) => {
  await stub(page, true);
  await setup(page);
  await expect(page.locator("#skirmish-form")).toHaveCSS(
    "border-image-source",
    /blob:/,
  );
  await expect(page.locator("#skirmish-form .parchment-panel")).toHaveCSS(
    "border-image-source",
    /blob:/,
  );
  await expect(page.locator("#player-banner")).toHaveCSS(
    "background-image",
    /blob:/,
  );
  await expect(page.locator(".colour-swatch").first()).toHaveText("");
});

for (const [width, height] of [
  [1920, 1080],
  [1366, 768],
] as [number, number][]) {
  test(`setup with the family frames fits ${width}x${height}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await stub(page, true);
    await setup(page);
    await expect(page.locator("#skirmish-form")).toHaveCSS(
      "border-image-source",
      /blob:/,
    );
    const start = await page.locator("#start-game").boundingBox();
    if (!start) throw new Error("Start Game button missing");
    expect(start.y + start.height).toBeLessThanOrEqual(height);
  });
}

test("without a pack nothing is set and nothing is logged", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error" && !/404/.test(message.text()))
      errors.push(message.text());
  });
  await stub(page, false);
  await setup(page);
  await page.getByRole("button", { name: /Your civilisation/ }).click();
  await page
    .getByRole("dialog", { name: "Choose civilisation" })
    .getByRole("button", { name: /Japanese/ })
    .click();
  await page.waitForTimeout(500);
  await expect(page.locator("html")).not.toHaveAttribute(
    "data-ui-family",
    /.+/,
  );
  expect(
    await page.locator("html").evaluate((el) => el.style.cssText),
  ).not.toContain("--ui-topbar");
  expect(errors).toEqual([]);
});
