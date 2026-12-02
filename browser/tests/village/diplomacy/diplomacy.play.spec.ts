import { expect } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { postcardFields } from "../../wire/combat.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("shows each seat's civilisation in play", async ({ page, request }) => {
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
  }
  await page.getByText("Scoreboard", { exact: true }).click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const opponent = page.locator("#diplomacy-rows").getByRole("rowheader");
  await expect(opponent).toContainText("Riverfolk");
  await expect(opponent.locator("img")).toBeVisible();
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
  test.setTimeout(95_000);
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

  await stance.selectOption({ label: "Enemy" });
  await expect(stance).toHaveValue("0");
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await expect(
    page.getByRole("status").filter({ hasText: "Lyon surrendered to you." }),
  ).toBeVisible({ timeout: 30_000 });
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await expect(log).toContainText("Lyon surrendered to you.");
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
    page.getByRole("list", { name: "Match messages" }),
  ).toContainText("Lyon → You: Our scouts have sighted your forces.");
});

test("places an allied flare on the minimap without moving the camera", async ({
  page,
  request,
}) => {
  test.setTimeout(95_000);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await page.locator("#unpause-game").click();

  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await page
    .getByRole("combobox", { name: "Request", exact: true })
    .selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  const log = page.getByRole("list", { name: "Message log" });
  await expect(log).toContainText(
    "Lyon → You: Accepted · Agree to an alliance",
  );
  await expect(
    page.getByRole("combobox", { name: "Stance toward Lyon" }),
  ).toHaveValue("2");
  await page.getByRole("button", { name: "Send tribute to Lyon" }).click();
  await expect(log).toContainText("You → Lyon: Sent 100 food in tribute.");
  await page.getByRole("button", { name: "Close diplomacy" }).click();

  const signal = page.getByRole("button", { name: "Signal allies" });
  await signal.click();
  await expect(signal).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(signal).toHaveAttribute("aria-pressed", "false");

  const minimap = page.locator("#minimap");
  const camera = await minimap.getAttribute("data-camera-x");
  await signal.click();
  const map = page.locator("#minimap-map");
  const bounds = await map.boundingBox();
  if (!bounds) throw new Error("The minimap is missing");
  await map.click({ position: { x: bounds.width / 2, y: bounds.height / 2 } });
  await expect(minimap.locator("[data-allied-flare]")).toBeVisible();
  await expect(signal).toHaveAttribute("aria-pressed", "false");
  await expect(minimap).toHaveAttribute("data-camera-x", camera ?? "");
  await expect(minimap.locator("[data-allied-flare]")).toHaveCount(0, {
    timeout: 8000,
  });
});
