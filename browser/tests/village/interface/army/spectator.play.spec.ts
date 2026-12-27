import { expect } from "@playwright/test";
import { test } from "../../../../server.js";

const table = {
  tick: 600,
  tick_hz: 10,
  paused: false,
  speed_percent: 100,
  clock: false,
  players: [1, 2, 3].map((id) => ({
    id,
    name: `Realm ${id}`,
    kind: id === 2 ? "human" : "ai",
    town_centers: [{ x: 100 * id, y: 90 }],
    status: "active",
    score: [100 - id],
    age: "Castle",
    population: 10,
    army: { size: 5 },
    resources: { food: 1, wood: 2, gold: 3, stone: 4 },
  })),
  armies: [{ general: 40, player: 2, size: 5, x: 300, y: 310 }],
  fights: [{ fighters: 9, x: 500, y: 510, players: { "2": 3, "3": 6 } }],
};

const panelPage = `<button id="see-everything" aria-pressed="false"></button>
  <span id="connection">connected</span>
  <button id="reconnect" onclick="this.dataset.clicks = Number(this.dataset.clicks || 0) + 1; document.getElementById('connection').textContent = 'connecting'"></button>
  <aside id="spectator" hidden data-player="1">
    ${["pause", "slower", "faster", "fights"].map((name) => `<button data-part="${name}"></button>`).join("")}
    ${["time", "speed", "clock", "note"].map((name) => `<span data-part="${name}"></span>`).join("")}
    <select data-part="army"></select>
    <form data-part="seek"><input data-part="minutes"></form>
    <table><tbody data-part="players"></tbody></table>
  </aside>`;

test("a followed army or fight is shown through the eyes of a player who sees it", async ({
  page,
}) => {
  await page.route("**/spectate-test**", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: panelPage,
    }),
  );
  await page.route("**/spectate", (route) => route.fulfill({ json: table }));
  await page.goto("/spectate-test?spectate=1");
  await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initSpectator } = await import("/interface/spectate/panel.js");
    initSpectator();
  });
  const panel = page.locator("#spectator");
  await expect(panel.locator("tbody tr")).toHaveCount(3);
  // An address without a place begins at the person's capital.
  await expect(panel).toHaveAttribute("data-x", "200");
  // Stone is the last stock column; a page that may not set the clock shows none.
  await expect(
    panel.locator("tbody tr").first().locator("td").nth(7),
  ).toHaveText("4");
  await expect(panel.locator('[data-part="clock"]')).toHaveAttribute(
    "hidden",
    "",
  );

  await panel.locator('[data-part="army"]').selectOption("40");
  await expect(panel).toHaveAttribute("data-x", "300");
  await expect(panel).toHaveAttribute("data-player", "2");

  // Realm 2 fights there too, so its view stays although realm 3 has more men.
  await panel.locator('[data-part="fights"]').click();
  await expect(panel).toHaveAttribute("data-x", "500");
  await expect(panel).toHaveAttribute("data-player", "2");

  await panel.evaluate((node) => node.setAttribute("data-player", "1"));
  await panel.locator('[data-part="fights"]').click();
  await panel.locator('[data-part="fights"]').click();
  await expect(panel).toHaveAttribute("data-player", "3");

  // The whole map shows every place, so the chosen player stays.
  await page.evaluate(() => {
    document
      .getElementById("see-everything")
      ?.setAttribute("aria-pressed", "true");
    document.getElementById("spectator")?.setAttribute("data-player", "1");
  });
  await panel.locator('[data-part="army"]').selectOption("40");
  await expect(panel).toHaveAttribute("data-x", "300");
  await expect(panel).toHaveAttribute("data-player", "1");

  // A connection the server ended is made again, once.
  const reconnect = page.locator("#reconnect");
  await expect(reconnect).not.toHaveAttribute("data-clicks", /./);
  await page.evaluate(() => {
    const status = document.getElementById("connection");
    if (status) status.textContent = "map changed; reconnecting";
  });
  await expect(reconnect).toHaveAttribute("data-clicks", "1");
  await expect(page.locator("#connection")).toHaveText("connecting");
});

test("a click finds the unit drawn there, else the army or town of the far view", async ({
  page,
}) => {
  await page.goto("/health");
  const found = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { thingAt } = await import("/interface/spectate/card.js");
    const camera = { center: [100, 100], zoom: 0.5, width: 800, height: 600 };
    const table = {
      armies: [{ player: 2, size: 40, x: 104, y: 104 }],
      players: [{ id: 3, town_centers: [{ x: 96, y: 96 }] }],
    };
    const militia = { player: 1, kind: "Militia", hp: 40, x: 400, y: 420 };
    const at = (x: number, y: number, actors: object[] = []) =>
      thingAt([x, y], actors, table, camera);
    return [
      at(402, 425, [militia]),
      at(402, 425, [{ ...militia, hp: 0 }]),
      at(400, 428),
      at(400, 172),
      at(10, 10),
    ].map((thing) => thing && [thing.player, thing.kind]);
  });
  // The army stands 8 tiles down the screen: 8 * 32 * 0.5 below the middle.
  expect(found).toEqual([
    [1, "unit"],
    [2, "army"],
    [2, "army"],
    [3, "town"],
    undefined,
  ]);
});

test("a click opens the card after the client has put another canvas in place", async ({
  page,
}) => {
  await page.goto("/health");
  await page.evaluate(async () => {
    document.body.innerHTML =
      '<div id="playground"><canvas id="scene" width="400" height="300"></canvas></div><section id="minimap" data-camera-x="100" data-camera-y="100" data-zoom="0.5"></section>';
    // @ts-expect-error Served browser module.
    const { initCard } = await import("/interface/spectate/card.js");
    initCard(() => ({ armies: [], players: [] }));
    const next = document.createElement("canvas");
    next.id = "scene";
    next.width = 400;
    next.height = 300;
    next.dataset.actors = JSON.stringify([
      { player: 1, kind: "Militia", hp: 40, x: 200, y: 150 },
    ]);
    document.getElementById("scene")?.replaceWith(next);
  });
  const box = await page.locator("#scene").boundingBox();
  await page.mouse.click((box?.x ?? 0) + 200, (box?.y ?? 0) + 150);
  await expect(page.locator("#playground > div")).toHaveCount(1);
});

test("without the secret a match is refused once and a click opens no card", async ({
  page,
}) => {
  let refused = true;
  await page.clock.install();
  await page.route("**/spectate-test**", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `${panelPage}<div id="playground"><canvas id="scene" width="400" height="300"></canvas></div>
        <section id="minimap" data-camera-x="100" data-camera-y="100" data-zoom="0.5"></section>`,
    }),
  );
  await page.route("**/spectate", (route) =>
    refused
      ? route.fulfill({ status: 403, body: "a person plays this match" })
      : route.fulfill({ json: table }),
  );
  await page.route("**/admin/session", (route) =>
    route.fulfill({
      json: { configured: true, access: false, watch: !refused },
    }),
  );
  const open = async () => {
    await page.goto("/spectate-test?spectate=1");
    await page.evaluate(async () => {
      // @ts-expect-error Served browser module.
      const { initSpectator } = await import("/interface/spectate/panel.js");
      initSpectator();
    });
  };
  await open();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator('[data-part="note"]')).toHaveText(
    "a person plays this match",
  );
  await page.clock.runFor(10_000);
  await expect(dialog).toHaveCount(0);

  // A match open to all shows its table, but the record behind a card stays closed.
  refused = false;
  await open();
  await expect(page.locator("#spectator tbody tr")).toHaveCount(3);
  await page.evaluate(() => {
    const scene = document.getElementById("scene");
    if (scene)
      scene.dataset.actors = JSON.stringify([
        { player: 1, kind: "Militia", hp: 40, x: 200, y: 150 },
      ]);
  });
  await page.locator("#scene").click({ position: { x: 200, y: 150 } });
  await page.clock.runFor(3000);
  await expect(page.locator("#playground > div")).toHaveCount(0);
  await expect(dialog).toHaveCount(0);
});
