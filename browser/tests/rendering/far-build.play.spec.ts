import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { forceWebGl } from "./backends.js";
import { fiveVillagerFixture } from "../village/fixtures/village.js";
import { openTab } from "./fixtures/cockpit-tabs.js";

test("far construction spends real stock through the ordinary validated build order", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await forceWebGl(page);
  await gameAssets(page);
  await page.goto("/?play=1#x=128&y=128&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  const population = page.locator("#population");
  // Before the first village snapshot the HUD reads "0/0"; a cap of zero is
  // not a measurement, so wait for the owner's real population cap. The cap
  // comes from the very read that matched: matching with one call and reading
  // the text with another let a HUD refresh between them hand back a cap of 0
  // (CI: expected /5$ while the HUD showed 4/15 and then 4/20).
  let beforeCap = 0;
  await expect
    .poll(async () => {
      const cap = /^\d+\/([1-9]\d*)$/.exec(
        (await population.textContent()) ?? "",
      )?.[1];
      beforeCap = Number(cap ?? 0);
      return beforeCap;
    })
    .toBeGreaterThan(0);
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.mouse.move(650, 380);
  await expect(page.locator("#far-footprint")).toHaveAttribute(
    "data-valid",
    "true",
  );
  await page.mouse.click(650, 380);
  await expect(page.locator("#far-building")).toContainText(
    "Accepted 1 building order",
  );
  await expect(page.locator("#stockpile-wood")).toHaveText("9975");
  await expect(population).toHaveText(new RegExp(`/${beforeCap + 5}$`), {
    timeout: 35_000,
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
});

test("disconnect clears an unacknowledged far build without requiring Welcome or reload", async ({
  page,
}) => {
  await gameAssets(page, true);
  await forceWebGl(page);
  let disconnect: (() => void) | undefined;
  await fiveVillagerFixture(page, (bytes, socket) => {
    if (bytes[0] === 8)
      disconnect = () =>
        socket.close({ code: 1011, reason: "Test connection reset" });
  });
  await page.goto("/?play=1#x=8192&y=8192&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.mouse.click(700, 340);
  await expect(page.locator("#far-building")).toContainText("Submitting");
  await page.routeWebSocket("**/game/ws", (socket) =>
    socket.onMessage(() => {}),
  );
  if (!disconnect) throw new Error("Missing unacknowledged build");
  disconnect();
  await expect(page.locator("#far-building")).toContainText("not confirmed");
  await expect(page.locator("#far-building")).not.toContainText("Submitting");
});

test("far placement sends a row of orders while acknowledgements are outstanding", async ({
  page,
}) => {
  await gameAssets(page, true);
  await forceWebGl(page);
  let received = 0;
  await fiveVillagerFixture(page, (bytes) => {
    if (bytes[0] === 8) received++;
  });
  await page.goto("/?play=1#x=8192&y=8192&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.keyboard.down("Shift");
  try {
    for (let n = 0; n < 24; n++) {
      await page.mouse.click(700 + (n % 8) * 5, 320 + Math.floor(n / 8) * 6);
    }
  } finally {
    await page.keyboard.up("Shift");
  }
  await expect.poll(() => received).toBe(24);
});

test("a villager selected before zooming out is the one sent to a far foundation", async ({
  page,
}) => {
  await gameAssets(page, true);
  await forceWebGl(page);
  const crews: number[] = [];
  await fiveVillagerFixture(page, (bytes) => {
    // A build order: its kind, its sequence, then how many builders it names.
    if (bytes[0] === 8) crews.push(bytes[2] ?? -1);
  });
  await page.goto("/?play=1#x=8192&y=8192&zoom=1");
  await expect(page.locator("#population")).toHaveText("6/10");
  const scene = page.locator("#scene");
  const actors = JSON.parse(
    (await scene.getAttribute("data-actors")) ?? "[]",
  ) as { kind: string; x: number; y: number }[];
  const worker = actors.find((actor) => actor.kind === "Villager");
  if (!worker) throw new Error("Fixture villager missing");
  await page.mouse.click(worker.x, worker.y);
  await expect(page.locator("#build-menu")).toBeVisible();
  await page.evaluate(() => {
    location.hash = "x=8192&y=8192&zoom=.04";
  });
  await expect(scene).toHaveAttribute("data-lod", "markers");
  await openTab(page, "build");
  await page.locator('[aria-label="Building type"] [data-id="1"]').click();
  await page.mouse.click(700, 340);
  await expect.poll(() => crews).toEqual([1]);
});

test("one click lays out a war camp of ordinary building orders and pays its shown price", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await forceWebGl(page);
  await gameAssets(page);
  await page.goto("/?play=1#x=128&y=128&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  const wood = page.locator("#stockpile-wood");
  await expect(wood).toHaveText("10000");
  await page.locator('[aria-label="War camp size"] button').first().click();
  await page.locator('[aria-label="War camp"] [data-id="0"]').click();
  await page.mouse.move(650, 380);
  await expect(page.locator("#far-footprint")).toHaveAttribute(
    "data-valid",
    "true",
  );
  const status = page.locator("#far-building p");
  await expect(status).toContainText("military buildings");
  const plan = (await status.textContent()) ?? "";
  const price = Number(/(\d+) wood/.exec(plan)?.[1]);
  const sites = await page.locator("#far-footprint polygon").count();
  expect(sites, plan).toBeGreaterThan(1);
  await page.mouse.click(650, 380);
  await expect(status).toContainText(`Accepted ${sites} building orders`);
  await expect(wood).toHaveText(String(10000 - price));
});

test("a camp the player laid out is kept by the match and stands as it was drawn", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await forceWebGl(page);
  await gameAssets(page);
  const url = "/?play=1#x=128&y=128&zoom=.04";
  await page.goto(url);
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await page.getByRole("button", { name: "Edit war camp" }).click();
  const editor = page.locator("#camp-editor");
  await expect(editor).toBeVisible();
  // It starts as the default camp; what lacks its age stays on the plan.
  await expect(editor.locator("li", { hasText: "House" })).toHaveText(
    "10 × House",
  );
  await expect(editor.locator(".camp-later")).toContainText(
    "Siege Workshop (Castle Age",
  );
  const ground = editor.locator("canvas");
  await expect(ground).toHaveAttribute("data-whole", "true");
  // The price is that of the buildings listed, without those left out for now.
  const sums = await editor.evaluate(async (dialog) => {
    const { buildingKinds, names } = await import(
      "/interface/menu/catalog.js" as string
    );
    const rules = (
      window as unknown as {
        aoeBuildings: { buildings: { cost: number[] }[] };
      }
    ).aoeBuildings.buildings;
    const later = dialog.querySelector(".camp-later")?.textContent ?? "";
    const sums = { now: 0, later: 0 };
    for (const row of dialog.querySelectorAll("li")) {
      const [count, name] = (row.textContent ?? "").split(" × ");
      const code = buildingKinds.findIndex(
        (kind: string) => names[kind] === name,
      );
      const wood = Number(count) * (rules[code]?.cost[1] ?? NaN);
      sums[later.includes(name ?? "") ? "later" : "now"] += wood;
    }
    return sums;
  });
  expect(sums.now).toBeGreaterThan(0);
  expect(sums.later).toBeGreaterThan(0);
  await expect(editor.locator("dl")).toContainText(
    `${sums.now.toLocaleString("en")} wood`,
  );
  await expect(editor.locator(".camp-later")).toContainText(
    `${sums.later} wood`,
  );
  const box = await ground.boundingBox();
  if (!box) throw new Error("the ground plan is not on the page");
  // A building past the edge widens the plan, and the same point is then other
  // ground: zoom out first, so both clicks mean one place below the camp.
  await ground.evaluate((canvas) => {
    const { x, y, width, height } = canvas.getBoundingClientRect();
    canvas.dispatchEvent(
      new WheelEvent("wheel", {
        clientX: x + width / 2,
        clientY: y + height / 2,
        deltaY: 200,
        cancelable: true,
      }),
    );
  });
  const far = { x: box.width / 2, y: box.height * 0.86 };
  await editor.locator('[data-kind="1"]').click();
  await ground.click({ position: far });
  await expect(editor.locator("li", { hasText: "House" })).toHaveText(
    "11 × House",
  );
  // Hold the tool on the new house through a redraw. Until the pointer
  // moves, the building under it is only a possible drag target.
  const errors: string[] = [];
  const onError = (error: Error) => errors.push(error.message);
  page.on("pageerror", onError);
  await ground.hover({ position: far });
  await page.mouse.down();
  await page.evaluate(
    () =>
      new Promise<void>((done) =>
        requestAnimationFrame(() => requestAnimationFrame(() => done())),
      ),
  );
  await page.mouse.up();
  await expect(editor.locator(".camp-status")).toHaveText(
    "Something stands there already",
  );
  page.off("pageerror", onError);
  expect(errors).toEqual([]);
  // With the house still chosen, a drag moves the ground: the same point is other ground.
  const drag = async (from: { x: number; y: number }, by: number) => {
    await page.mouse.move(box.x + from.x, box.y + from.y);
    await page.mouse.down();
    await page.mouse.move(box.x + from.x, box.y + from.y + by, { steps: 4 });
    await page.mouse.up();
  };
  const bare = { x: 24, y: box.height * 0.86 };
  await drag(bare, -box.height * 0.2);
  await expect(editor.locator("li", { hasText: "House" })).toHaveText(
    "11 × House",
  );
  await ground.click({ position: far });
  await expect(editor.locator("li", { hasText: "House" })).toHaveText(
    "12 × House",
  );
  // Beside it, along one side, the plan writes the free tiles between the two.
  await ground.hover({
    position: { x: far.x + box.height * 0.16, y: far.y + box.height * 0.08 },
  });
  await expect(ground).toHaveAttribute("data-gaps", /\d/);
  await ground.press("ArrowDown");
  await ground.click({ position: far });
  await expect(editor.locator("li", { hasText: "House" })).toHaveText(
    "13 × House",
  );
  // A gate turned where it stands is measured as it stands now, and again after Undo.
  const beside = { x: far.x - box.height * 0.2, y: far.y - box.height * 0.1 };
  await editor.locator('[data-kind="15"]').click();
  await ground.click({ position: beside });
  await expect(editor.locator("li", { hasText: "Palisade Gate" })).toHaveText(
    "1 × Palisade Gate",
  );
  await ground.press("Escape");
  await ground.click({ position: beside });
  await expect(ground).toHaveAttribute("data-gaps", /\d/);
  const unturned = (await ground.getAttribute("data-gaps")) ?? "";
  await editor.getByRole("button", { name: "Turn gate" }).click();
  await expect(ground).not.toHaveAttribute("data-gaps", unturned);
  await editor.getByRole("button", { name: "Undo" }).click();
  await expect(ground).toHaveAttribute("data-gaps", unturned);
  await editor.getByRole("button", { name: "Take away" }).click();
  await editor.locator("input").fill("Front");
  await editor.getByRole("button", { name: "Save", exact: true }).click();
  await expect(editor.locator(".camp-status")).toContainText("Saved as");
  await editor.getByRole("button", { name: "Save and place" }).click();
  await expect(editor).toBeHidden();
  await expect(page.locator("#scene")).toHaveAttribute("data-camp", "armed");

  // Another visit finds the camp with the match, not in the browser.
  await page.evaluate(() => localStorage.clear());
  await page.goto("about:blank");
  await page.goto(url);
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await page
    .getByRole("group", { name: "Your war camps" })
    .getByRole("button", { name: "Front" })
    .click();
  await page.mouse.move(650, 380);
  const status = page.locator("#far-building p");
  await expect(status).toContainText("wait for a later age");
  await expect(page.locator("#far-footprint")).toHaveAttribute(
    "data-valid",
    "true",
  );
  const sites = await page.locator("#far-footprint polygon").count();
  await page.mouse.click(650, 380);
  await expect(status).toContainText(`Accepted ${sites} building orders`);

  // The camps belong to that match: the next one starts without them. This
  // reset does not tell the pages of the old world, so visit the new one.
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await page.goto("about:blank");
  await page.goto(url);
  await expect(page.locator("#connection")).toHaveText("connected");
  await openTab(page, "build");
  await expect(
    page.getByRole("button", { name: "Edit war camp" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Front", includeHidden: true }),
  ).toHaveCount(0);
});
