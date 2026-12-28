import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { selectWorker } from "../input/fixture.js";
import { playerState, productionFixture } from "./fixture.js";

test.setTimeout(90_000);

test("villagers see additional Town Centers from Castle Age", async ({
  page,
}) => {
  const { update } = await productionFixture(page, []);
  await selectWorker(page);
  await page.locator("#build-menu").click();
  const build = page.locator("#build-town-center");
  await expect(build).toBeVisible();
  await expect(build).toBeDisabled();
  update(playerState(1, 2 ** 2));
  await expect(build).toBeDisabled();
  update(playerState(2, 2 ** 2 + 2 ** 14));
  await expect(build).toBeEnabled();
  await build.click();
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-order-mode",
    "build",
  );
});

// Building kind 24 is the Wonder, shown as the Palace (#1973). Castle Age is
// age 2 with Feudal and Castle researched (techs 2 and 14).
const palaceSeats = [
  ["chancellor", "Chancellor"],
  ["marshal", "Marshal"],
  ["admiral", "Admiral"],
  ["spymaster", "Spymaster"],
  ["high-chaplain", "High Chaplain"],
  ["master-of-coin", "Master of Coin"],
];

test("a Castle Age village with a Palace shows the six council seats at 1000 gold each", async ({
  page,
}) => {
  const { update } = await productionFixture(
    page,
    [{ id: 40, kind: 24, x: 8185, y: 8190 }],
    2,
    2 ** 2 + 2 ** 14,
  );
  const actor = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.id === 40),
  );
  if (!actor) throw new Error("Palace missing");
  await page.route("**/game/council", (route) =>
    route.fulfill({ json: { available: false, seats: {} } }),
  );
  await page.mouse.click(actor.x, actor.y);
  await expect(page.locator("#palace-screen")).toBeVisible();
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await expect(page.locator("#selection-name")).toHaveText("Palace");
  for (const [slug, name] of palaceSeats) {
    const train = page.locator(`#train-${slug}`);
    await expect(train, name).toBeVisible();
    await expect(train, name).toBeEnabled();
    await expect(train, name).toHaveAttribute("title", /1000 gold/);
    await expect(train, name).not.toHaveAttribute("title", /food|wood|stone/);
  }
  // The council board shows every seat, all vacant until one is trained (#2021).
  const tiles = page.locator("#council-seats .seat-tile");
  await expect(tiles).toHaveCount(6);
  const rule = page.locator("#council-seats .seat-rule");
  await expect(rule).toContainText("0 of 6 seats filled");
  await expect(rule).toContainText("open the Palace for reports");
  await expect(
    page.locator('#council-seats .seat-tile[data-state="vacant"]'),
  ).toHaveCount(6);
  // The Palace screen (#2027) shows each seat, the truth about it and where to fill it.
  await page.getByRole("button", { name: "Open the Palace" }).click();
  const screen = page.locator("#palace-screen");
  await expect(screen).toBeVisible();
  await expect(screen).toContainText("No adviser");
  await expect(screen.locator(".palace-seat")).toHaveCount(6);
  // Nothing is sold while a seat does nothing.
  await expect(screen.getByRole("button", { name: /Appoint/ })).toHaveCount(0);
  await expect(screen.getByText("Train from the Palace panel")).toHaveCount(6);
  await expect(screen.locator('[data-seat="Marshal"]')).toContainText(
    "(Castle)",
  );
  await expect(screen.locator('[data-seat="Admiral"]')).toContainText(
    "cannot be trained yet",
  );
  await screen.getByRole("button", { name: "Close" }).click();
  await expect(screen).toBeHidden();
  // Dark Age cannot train them.
  update(playerState(0));
  await expect(page.locator("#train-chancellor")).toBeDisabled();
});

test("the King's ledger shows a seat, its budget, verdicts and map destination", async ({
  page,
}) => {
  const seat = {
    share: 30,
    spent: [270, 0, 0, 0],
    history: ["The ford is secure."],
    managers: ["General 14"],
    orders: [
      "asks",
      "accepted",
      "in progress",
      "done",
      "held by the King",
      "refused: deadline passed",
    ].map((status, id) => ({
      id: id + 1,
      status,
      goal: "march",
      actor: "General 14",
      place: "Castle 9",
      target: [35, 40],
      cost: [100, 0, 0, 0],
    })),
  };
  await page.route("**/council-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/theme.css"><link rel="stylesheet" href="/interface/hierarchy/palace.css"><body></body>',
    }),
  );
  await page.route("**/game/council", (route) => {
    const cmd = route.request().postDataJSON();
    if (cmd.seat === "Marshal") {
      for (const order of seat.orders) {
        if (order.id === cmd.approve || order.id === cmd.release) {
          order.status = "accepted";
        }
      }
      if (cmd.share !== undefined) seat.share = cmd.share;
    }
    return route.fulfill({
      json: {
        available: true,
        stock: [1000, 0, 0, 0],
        seats: { Marshal: seat },
      },
    });
  });
  await page.goto("/council-test");
  await page.evaluate(async () => {
    const { palaceScreen } = await import(
      "/interface/hierarchy/palace.js" as string
    );
    Object.assign(window, {
      aoeNavigation: {
        views: {
          go(x: number, y: number) {
            document.body.dataset.jump = [x, y].join(",");
          },
        },
      },
    });
    const panel = palaceScreen(() => {});
    const train = (note: string) =>
      panel.update([
        { seat: "Marshal", state: "seated", note: "Seated" },
        { seat: "Admiral", state: "training", note },
      ]);
    train("Training 10%");
    let progress = 10;
    window.addEventListener("progress-test", () => {
      progress += 1;
      train(`Training ${progress}%`);
    });
    panel.open();
  });
  const click = (name: string) =>
    page.getByRole("button", { name, exact: true }).click();
  const bar = page.locator(".seat-use span");
  await expect(bar).toHaveAttribute("style", /90%/);
  const sameSlider = () =>
    page.getByRole("slider").evaluate((slider) => {
      window.dispatchEvent(new Event("progress-test"));
      return slider.isConnected;
    });
  expect(await sameSlider()).toBe(true);
  await expect(page.locator(".palace-seats")).toContainText("Training 11%");
  await page.getByRole("slider").press("ArrowRight");
  await expect(bar).toHaveAttribute("style", /88%/);
  await click("Orders");
  const rows = page.locator(".royal-ledger tr");
  await expect(rows).toHaveCount(6);
  await expect(rows.locator(".order-state")).toHaveText([
    "refused: deadline passed",
    "held by the King",
    "done",
    "in progress",
    "accepted",
    "asks the King",
  ]);
  const colors = await rows
    .locator(".order-state")
    .evaluateAll((states) =>
      states.map((state) => getComputedStyle(state).color),
    );
  expect(colors).toEqual([
    "rgb(123, 29, 18)",
    "rgb(107, 60, 138)",
    "rgb(91, 68, 41)",
    "rgb(47, 98, 216)",
    "rgb(47, 107, 42)",
    "rgb(154, 90, 16)",
  ]);
  await click("Approve");
  await expect(rows.last()).toContainText("accepted");
  await click("Release");
  await expect(rows.nth(1)).toContainText("accepted");
  await click("Marshal");
  expect(await sameSlider()).toBe(true);
  await expect(page.locator(".manager-report")).toContainText("General 14");
  await expect(page.locator(".royal-ledger tr")).toHaveCount(6);
  await rows.last().click();
  await expect(page.locator("body")).toHaveAttribute("data-jump", "35.5,40.5");
  await expect(page.locator("#palace-screen")).toBeHidden();
});
