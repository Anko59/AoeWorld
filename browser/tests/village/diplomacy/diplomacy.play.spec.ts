import { expect, type Page } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { postcardFields } from "../../wire/combat.js";
import { actors } from "../fixtures/actors.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("shows each seat's civilisation in play", async ({ page, request }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  test.setTimeout(95_000);
  await gameAssets(page, true);
  await page.route(/\/civilisations\/match\/\d+$/, (route) =>
    route.fulfill({
      json: [
        {
          player: 0,
          civilisation: 2,
          name: "Northlanders",
          emblem: "/civilisations/2/emblem",
        },
        {
          player: 1,
          civilisation: 4,
          name: "Riverfolk",
          emblem: "/civilisations/4/emblem",
        },
      ],
    }),
  );
  await page.route(/\/civilisations\/\d+\/emblem$/, (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><circle cx="6" cy="6" r="6" fill="gold"/></svg>',
    }),
  );
  expect((await request.post("/maps/reset?scenario=diplomacy")).status()).toBe(
    204,
  );
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  const summaryBackground = await page
    .locator("#scoreboard summary")
    .evaluate((el) => getComputedStyle(el).backgroundImage);
  const menuBackground = await page
    .getByRole("button", { name: "Menu", exact: true })
    .evaluate((el) => getComputedStyle(el).backgroundImage);
  expect(summaryBackground).toContain("linear-gradient");
  expect(menuBackground).toContain("linear-gradient");
  await page.getByText("Scoreboard", { exact: true }).click();
  const scoreboard = page.locator("#scoreboard-players");
  for (const [name, id] of [
    ["Northlanders", 2],
    ["Riverfolk", 4],
  ] as const) {
    const row = scoreboard.getByRole("rowheader").filter({ hasText: name });
    await expect(row).toBeVisible();
    await expect(row.locator("img")).toHaveAttribute(
      "src",
      `/civilisations/${id}/emblem`,
    );
    await expect(row.locator("img")).toHaveJSProperty("naturalWidth", 12);
    await expect(row.locator("img")).toHaveCSS("width", "32px");
  }
  await page.getByText("Scoreboard", { exact: true }).click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const opponent = page.locator("#diplomacy-rows").getByRole("rowheader");
  await expect(opponent).toContainText("Riverfolk");
  await expect(opponent.locator("img")).toBeVisible();
  await expect(opponent.locator("img")).toHaveCSS("width", "32px");
  await expect(opponent.locator("img")).toHaveAttribute(
    "src",
    "/civilisations/4/emblem",
  );
  await page.getByRole("button", { name: "Close diplomacy" }).click();

  await centerVillage(page, true);
  const owner = page.locator("#selection-owner");
  await expect(owner).toContainText("Northlanders");
  await expect(owner.locator("img")).toBeVisible();
  await expect(owner.locator("img")).toHaveAttribute(
    "src",
    "/civilisations/2/emblem",
  );
  await page.getByRole("button", { name: "Find next idle villager" }).click();
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  await expect(owner).toContainText("Northlanders");
  await expect(owner.locator("img")).toBeVisible();
  await expect(owner.locator("img")).toHaveAttribute(
    "src",
    "/civilisations/2/emblem",
  );
});

test("Lyon answers through the diplomacy log and surrenders after its Town Center falls", async ({
  page,
  request,
}) => {
  // The surrender waits for the cannons to bring the Town Center down in game
  // time, which a loaded CI runner stretches well past 30 s of wall time (#2080).
  test.setTimeout(120_000);
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  // Keep Lyon's Town Center clear of the minimap when the cannons are selected.
  await page.goto("/?play=1#x=123&y=106&zoom=.65");
  const canvas = page.locator("#scene");
  await expect(canvas).toHaveAttribute("data-connected", "true");
  await freshHud(page);
  const scene = await actors(page);
  const cannon = scene.find((a) => a.owned && a.kind === "BombardCannon");
  const town = scene.find((a) => !a.owned && a.kind === "TownCenter");
  if (!cannon || !town)
    throw new Error("Conquest cannon or Town Center missing");
  expect(town.hp).toBeGreaterThan(0);
  await page.mouse.dblclick(cannon.x, cannon.y);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "6");
  await page.locator("#unpause-game").click();
  // Prevent auto-fire from destroying Lyon while the panel is still open.
  await page.locator("#stance-no-attack").click();
  await expect(canvas).toHaveAttribute("data-selected-stance", "3");

  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const stance = page.getByRole("combobox", { name: "Stance toward Lyon" });
  const log = page.getByRole("list", { name: "Message log" });
  const messageKind = page.getByRole("combobox", {
    name: "Request",
    exact: true,
  });
  await messageKind.selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(log).toContainText("You → Lyon: Agree to an alliance");
  await expect(log).toContainText(
    "Lyon → You: Accepted · Agree to an alliance",
  );
  await expect(stance).toHaveValue("2");

  await messageKind.selectOption("tribute");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(log).toContainText("You → Lyon: Send 100 food");
  await expect(log).toContainText("Lyon → You: Accepted · Send 100 food");

  // The 8 s toast shows only the newest incoming line (+N in chat), so it may
  // name another Lyon message: record that Lyon's notice was shown at all.
  await page.evaluate(() => {
    const notice = document.getElementById("diplomacy-notice");
    if (!notice) throw new Error("#diplomacy-notice is missing");
    new MutationObserver(() => {
      if (!notice.hidden && notice.textContent?.includes("Lyon"))
        Reflect.set(window, "lyonNoticed", true);
    }).observe(notice, {
      attributes: true,
      childList: true,
      characterData: true,
      subtree: true,
    });
  });
  await stance.selectOption({ label: "Enemy" });
  await expect(stance).toHaveValue("0");
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await page.mouse.move(town.x, town.y);
  await expect(canvas).toHaveAttribute("data-command-cursor", "attack");
  await page.mouse.click(town.x, town.y, { button: "right" });
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  // The log is authoritative and persistent; the eight-second toast can come
  // and go while the AI is answering or the runner is busy.
  await expect(log).toContainText("Lyon surrendered to you.", {
    timeout: 60_000,
  });
  await expect
    .poll(async () => (await actors(page)).map((actor) => actor.id))
    .not.toContain(town.id);
  expect(await page.evaluate(() => Reflect.get(window, "lyonNoticed"))).toBe(
    true,
  );
});

test("the live scoreboard sorts scores and groups a new ally", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await freshHud(page);
  await page.getByText("Scoreboard", { exact: true }).click();
  const table = page.getByRole("table", { name: "Player scores" });
  const lyon = table.getByRole("row").filter({ hasText: "Lyon" });
  await expect(lyon).toContainText("Neutral");
  for (const name of [
    "Score",
    "Military",
    "Economy",
    "Technology",
    "Society",
  ]) {
    await expect(
      table.getByRole("columnheader", { name, exact: true }),
    ).toBeVisible();
  }
  const economy = table.getByRole("button", { name: "Economy", exact: true });
  const first = table.locator("tbody tr").first();
  await economy.click();
  await expect(
    table.getByRole("columnheader", { name: "Economy", exact: true }),
  ).toHaveAttribute("aria-sort", "descending");
  await expect(first).toContainText("Lyon");
  await economy.click();
  await expect(first).toContainText("(you)");
  const [total, ...components] = (
    await lyon.getByRole("cell").allTextContents()
  )
    .slice(1)
    .map((text) => Number(text.replaceAll(",", "")));
  expect(total).toBe(components.reduce((sum, component) => sum + component, 0));

  await page.locator("#unpause-game").click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await page
    .getByRole("combobox", { name: "Request", exact: true })
    .selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(page.getByRole("list", { name: "Message log" })).toContainText(
    "Accepted",
  );
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await expect(lyon).toContainText("Ally");
  await expect(table.getByText("Your alliance", { exact: true })).toBeVisible();
});

test("an earlier diplomacy frame cannot interrupt a camera subscription", async ({
  page,
  request,
}) => {
  test.setTimeout(95_000);
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  const subscribeTag = 1;
  const diplomacyTag = 15;
  let previous: { revision: number; frame: Buffer } | undefined;
  let panning = false;
  let replayed = false;
  let connections = 0;
  await page.routeWebSocket("**/game/ws", (socket) => {
    connections += 1;
    const server = socket.connectToServer();
    server.onMessage((frame) => {
      if (typeof frame !== "string") {
        const [kind, revision] = postcardFields(frame, 2);
        if (kind === diplomacyTag && revision !== undefined && !panning)
          previous = { revision, frame };
      }
      socket.send(frame);
    });
    socket.onMessage((frame) => {
      if (typeof frame !== "string" && panning && !replayed && previous) {
        const [kind, revision] = postcardFields(frame, 2);
        if (
          kind === subscribeTag &&
          revision !== undefined &&
          revision > previous.revision
        ) {
          socket.send(previous.frame);
          replayed = true;
        }
      }
      server.send(frame);
    });
  });
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  const diplomacy = page.getByRole("button", {
    name: "Diplomacy",
    exact: true,
  });
  await expect(diplomacy).toBeEnabled();
  await expect.poll(() => previous?.revision ?? 0).toBeGreaterThan(0);
  panning = true;
  await page.evaluate(() => {
    location.hash = "x=224&y=224&zoom=.8";
  });
  await expect.poll(() => replayed).toBe(true);

  // An accepted order proves the current view can still use the same socket.
  await page.locator("#unpause-game").click();
  await diplomacy.click();
  const stance = page.getByRole("combobox", { name: "Stance toward Lyon" });
  await expect(stance).toHaveValue("1");
  await stance.selectOption({ label: "Enemy" });
  await expect(stance).toHaveValue("0");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  expect(connections).toBe(1);
});

test("Rust AI contact produces a private line in match chat", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await freshHud(page);
  await page.locator("#unpause-game").click();
  await page.getByRole("button", { name: /^Chat/ }).click();
  await expect(
    page.getByRole("list", { name: "Diplomatic messages" }),
  ).toContainText("Lyon → You: Our scouts have sighted your forces.");
});

async function ready(page: Page, url: string) {
  await gameAssets(page, true);
  await page.goto(url);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
}

const openChat = (page: Page) =>
  page.getByRole("button", { name: /^Chat(?: \(\d+\))?$/ }).click();
const chat = (page: Page) => page.getByRole("dialog", { name: "Match chat" });

async function send(page: Page, message: string) {
  await chat(page).getByRole("textbox", { name: "Message" }).fill(message);
  await chat(page).getByRole("button", { name: "Send message" }).click();
}

test("private chat reaches another human seat before they are allies", async ({
  page,
  browser,
  request,
}) => {
  test.setTimeout(95_000);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-pair")).status(),
  ).toBe(204);
  await ready(page, "/?play=1#x=115&y=104&zoom=.65");
  const peer = await browser.newContext();
  try {
    const other = await peer.newPage();
    await ready(
      other,
      new URL("/?play=1#x=200&y=200&zoom=.65", page.url()).href,
    );
    await page.locator("#unpause-game").click();
    await openChat(page);
    await openChat(other);
    await chat(page)
      .getByRole("combobox", { name: "Send to" })
      .selectOption({ label: "Lyon" });
    await send(page, "Can we make peace?");
    await expect(
      chat(other).getByRole("list", { name: "Match messages" }),
    ).toContainText("Can we make peace?");
    await expect(
      chat(page).getByRole("list", { name: "Match messages" }),
    ).toContainText("Can we make peace?");
  } finally {
    await peer.close();
  }
});

test("Lyon answers numeric alliance and tribute requests", async ({
  page,
  request,
}) => {
  test.setTimeout(95_000);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  await ready(page, "/?play=1#x=115&y=104&zoom=.65");
  await page.locator("#unpause-game").click();
  await openChat(page);
  await expect(
    chat(page).getByRole("checkbox", { name: "Play taunt voices" }),
  ).not.toBeChecked();
  const log = chat(page).getByRole("list", { name: "Diplomatic messages" });
  await chat(page)
    .getByRole("combobox", { name: "Send to" })
    .selectOption({ label: "Lyon" });
  await send(page, "39");
  await expect(log).toContainText("Accepted · Agree to an alliance");
  await chat(page)
    .getByRole("combobox", { name: "Send to" })
    .selectOption({ label: "Allies" });
  await chat(page)
    .getByRole("checkbox", { name: "Require / for taunts" })
    .check();
  await send(page, "3");
  const messages = chat(page).getByRole("list", { name: "Match messages" });
  await expect(messages).toContainText("You → Allies: 3");
  await expect(log).not.toContainText("Send 100 food");
  await send(page, "/3");
  await expect(messages).toContainText("3 · Request food");
  await expect(log).toContainText("Accepted · Send 100 food");
});

test("the diplomacy panel reports both stances, allied units and the Allied Victory choice", async ({
  page,
  request,
}) => {
  test.setTimeout(95_000);
  await gameAssets(page, true);
  expect((await request.post("/maps/reset?scenario=diplomacy")).status()).toBe(
    204,
  );
  await page.goto("/?play=1#x=201&y=201&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await freshHud(page);
  const foreignVillager = async () => {
    const data = await page.locator("#scene").getAttribute("data-actors");
    const actors = JSON.parse(data ?? "[]") as {
      kind: string;
      owned: boolean;
    }[];
    return actors.some((actor) => actor.kind === "Villager" && !actor.owned);
  };
  await expect.poll(foreignVillager).toBe(false);
  await page.locator("#unpause-game").click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const row = page
    .locator("#diplomacy-rows")
    .getByRole("row", { name: /Lyon/ });
  await expect(
    page.getByRole("columnheader", { name: "Their stance" }),
  ).toBeVisible();
  const theirStance = row.getByRole("cell").first();
  const yourStance = row.getByRole("combobox", { name: "Stance toward Lyon" });
  await expect(theirStance).toHaveText("Enemy");
  await expect(yourStance).toHaveValue("0");
  await page
    .getByRole("combobox", { name: "Request", exact: true })
    .selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(theirStance).toHaveText("Ally");
  await expect(yourStance).toHaveValue("2");
  await expect(page.locator("#tribute-fee")).toHaveText("Tribute fee 30%");
  await page.locator("#tribute-resource").selectOption({ label: "Food" });
  await page.getByLabel("Amount", { exact: true }).fill("10");
  await row.getByRole("button", { name: "Send tribute to Lyon" }).click();
  await expect(page.locator("#diplomacy-result")).toHaveText(
    "Sent 10 food to Lyon.",
  );
  const victory = page.getByRole("checkbox", { name: "Allied Victory" });
  await expect(victory).not.toBeChecked();
  await victory.check();
  await expect(page.locator("#diplomacy-result")).toHaveText(
    "Allied Victory enabled.",
  );
  await expect(victory).toBeChecked();
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await expect(victory).toBeChecked();
  await victory.uncheck();
  await expect(page.locator("#diplomacy-result")).toHaveText(
    "Allied Victory disabled.",
  );
  await expect(victory).not.toBeChecked();
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  // Allies share market positions, not vision (#2103): Lyon's villagers stay
  // hidden while allied.
  await expect.poll(foreignVillager).toBe(false);
  const signal = page.getByRole("button", { name: "Signal allies" });
  await signal.click();
  await page.locator("#minimap-map").click();
  const flare = page.locator("#minimap [data-allied-flare]");
  await expect(flare).toBeVisible();
  await expect(flare).toHaveCount(0, { timeout: 8000 });
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await yourStance.selectOption("0");
  await expect(theirStance).toHaveText("Neutral");
  await expect(yourStance).toHaveValue("0");
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await expect.poll(foreignVillager).toBe(false);
});
