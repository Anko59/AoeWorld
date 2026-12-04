import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("the three offices use the same desktop slider layout", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.route("**/office-layout-fixture", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `
        <link rel="stylesheet" href="/interface/game.css">
        <link rel="stylesheet" href="/interface/bottom-menu.css">
        <main id="bottom-panel" data-frame="native">
          <section id="selection" style="--frame-height:192px">
            <div id="selection-content">
              <div id="selection-heading">Selected office</div>
              <div id="building-panel"></div>
            </div>
          </section>
        </main>`,
    }),
  );
  await page.goto("/office-layout-fixture");
  await page.evaluate(async () => {
    const steward = "/interface/steward/panel.js";
    const general = "/interface/general-panel.js";
    const { initSteward, initVassal } = await import(steward);
    const { initGeneralPanel } = await import(general);
    initSteward();
    initVassal();
    initGeneralPanel();
    Reflect.get(window, "aoeSteward").update(
      [],
      "Prefect",
      [1, 25, 25, 25, 25, 100, 1],
    );
  });
  const steward = page.getByRole("slider", { name: "Food weight" });
  await expect(steward).toBeVisible();
  const measure = (selector: string) =>
    page.locator(selector).evaluate((panel) => {
      const input = panel.querySelector('input[type="range"]');
      if (!input) throw new Error("Missing office slider");
      const { width, height, x } = input.getBoundingClientRect();
      return { width, height, x };
    });
  const standard = await measure("#steward-controls");
  await page.evaluate(() => {
    Reflect.get(window, "aoeSteward").update([], "", []);
    Reflect.get(window, "aoeVassal").update(
      [12, 0, 0, 0, 0, 50, 50, 50, 12],
      "Vassal",
    );
  });
  expect(await measure("#vassal-panel")).toEqual(standard);
  await page.evaluate(() => {
    Reflect.get(window, "aoeVassal").update([], "");
    const building = document.getElementById("building-panel");
    if (!building) throw new Error("Missing building panel");
    building.hidden = true;
    Reflect.get(window, "aoeGeneral").update([
      1, 0, 0, 0, 0, 20, 20, 20, 20, 20, 0, 0, 0, 0, 0, 0,
    ]);
  });
  await page.getByRole("tab", { name: "Trainer" }).click();
  const general = await measure("#general-panel");
  expect(general.width).toBe(standard.width);
  expect(general.height).toBe(standard.height);
  expect(standard.width).toBeGreaterThanOrEqual(240);
});

test("switching Castle occupants shows the selected Vassal’s settings and work", async ({
  page,
}) => {
  await page.route("**/vassal-panel-fixture", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<main id="selection-content"></main>',
    }),
  );
  await page.goto("/vassal-panel-fixture");
  await page.evaluate(async () => {
    const module = "/interface/steward/panel.js";
    const { initVassal } = await import(module);
    initVassal();
    const vassal = Reflect.get(window, "aoeVassal");
    Reflect.set(window, "orders", []);
    Reflect.set(window, "aoeBuildings", {
      command(action: number, code: number) {
        Reflect.get(window, "orders").push([
          action,
          code,
          vassal.selected(),
          ...vassal.settings(),
        ]);
      },
    });
    vassal.update(
      [12, 0, 0, 0, 77, 20, 50, 70, 12, 13],
      "20/20 military · development complete",
      "\n\nWatchTower at 92, 92",
      "Infantry · 6 holding\nArchers · 7 holding\nCavalry · 7 holding",
    );
  });

  const squads = page.getByRole("list", { name: "Defence squads" });
  await expect(squads.getByRole("listitem")).toHaveText([
    "Inf 6 hold",
    "Arc 7 hold",
    "Cav 7 hold",
  ]);
  await expect(
    page.getByLabel("Finished 77, Watch Tower at 92, 92"),
  ).toBeVisible();
  const chooser = page.getByRole("combobox", { name: "Vassal" });
  const speed = page.getByRole("slider", { name: "Building speed" });
  await speed.press("Home");
  await chooser.selectOption("13");
  await page.evaluate(() => {
    const vassal = Reflect.get(window, "aoeVassal");
    vassal.update(
      [vassal.selected(), 1, 1, 1, 0, 65, 35, 90, 12, 13],
      "20/20 military · UNDER ATTACK",
      "\nRoad at 92, 92\n",
      "Infantry · 12 attacking, 8 moving",
    );
  });
  await expect(chooser).toHaveValue("13");
  await expect(squads.getByRole("listitem")).toHaveText([
    "Inf 12 attack, 8 mov",
  ]);
  await expect(page.locator("#vassal-panel")).toHaveAttribute(
    "data-alert",
    "true",
  );
  await expect(speed).toHaveValue("90");
  await speed.press("End");
  expect(await page.evaluate(() => Reflect.get(window, "orders"))).toEqual([
    [18, 2, 12, 20, 50, 0],
    [18, 2, 13, 65, 35, 100],
  ]);
});

test("Castle sliders change the authoritative Vassal plan independently", async ({
  page,
  request,
}, testInfo) => {
  test.setTimeout(120_000);
  const { gameAssets } = await import("../../game-assets.js");
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=vassal-defense")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=92&y=92&zoom=1&renderer=canvas");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  const panel = page.locator("#vassal-panel");
  await expect(async () => {
    const actors = JSON.parse(
      (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
    ) as { kind: string; x: number; y: number }[];
    const castle = actors.find((a) => a.kind === "Castle");
    if (!castle) throw new Error("Castle has not rendered yet");
    await page.mouse.click(castle.x, castle.y - 8);
    await expect(panel).toBeVisible({ timeout: 1_000 });
  }).toPass({ timeout: 20_000 });

  await expect(panel.locator("[data-jobs=current]")).toContainText("Current");
  await expect(
    panel.getByRole("list", { name: "Defence squads" }),
  ).toContainText(/Inf \d+ (hold|mov|attack)/);
  const planned = panel.locator("[data-jobs=planned]");
  await expect(planned).toHaveText(/^Planned [1-9]\d*$/);
  await planned.hover();
  await expect(page.getByRole("tooltip")).toContainText(" at ");
  await page.locator("#scene").hover({ position: { x: 30, y: 100 } });

  const control = (name: string) => panel.getByRole("slider", { name });
  const controls = [
    control("Fortification strength"),
    control("Road density"),
    control("Building speed"),
  ] as const;
  const effect = (index: number) => panel.locator(`#vassal-effect-${index}`);
  const measurements: string[] = [];
  for (const control of controls) {
    await expect(control).toHaveAttribute("min", "0");
    await expect(control).toHaveAttribute("max", "100");
    await expect(control).toHaveValue("50");
  }
  const speed = controls[2];
  await speed.focus();
  await speed.press("Home");
  await expect(effect(2)).toContainText(/· 0 new foundations/);
  await expect(panel.locator("#vassal-status")).toContainText(
    "development paused",
  );
  measurements.push(await effect(2).innerText());
  for (const [i, low, high, hint] of [
    [0, /0 towers planned/, /[1-9]\d* towers planned/, /wall ring/],
    [1, /0 road tiles left/, /[1-9]\d* road tiles left/, /secondary/],
    [2, /· 0 new foundations/, /48 new foundations/, /income/],
  ] as const) {
    const slider = controls[i];
    await slider.hover();
    await expect(slider).toHaveAccessibleDescription(hint);
    await expect(page.getByRole("tooltip")).toContainText(hint);
    await slider.press("Home");
    await expect(effect(i)).toContainText(low, { timeout: 20_000 });
    measurements.push(await effect(i).innerText());
    await slider.press("End");
    await expect(effect(i)).toContainText(high, { timeout: 20_000 });
    measurements.push(await effect(i).innerText());
    for (const [other, control] of controls.entries()) {
      if (other !== i)
        await expect(control).toHaveValue(
          other < i ? "100" : other === 2 ? "0" : "50",
        );
    }
  }
  await testInfo.attach("Vassal plan measurements", {
    body: measurements.join("\n"),
    contentType: "text/plain",
  });
});

test("attacked Vassal shows its alert while a nearby General arrives and returns", async ({
  page,
  request,
}, testInfo) => {
  test.setTimeout(420_000);
  const { gameAssets } = await import("../../game-assets.js");
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=vassal-defense")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=108&y=94&zoom=0.25");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  const samples: unknown[] = [];
  const timer = setInterval(() => {
    void page
      .evaluate(() => ({
        clock: document.getElementById("game-clock")?.textContent,
        status: document.getElementById("vassal-status")?.textContent,
        actors: (
          JSON.parse(
            document.getElementById("scene")?.getAttribute("data-actors") ??
              "[]",
          ) as {
            kind: string;
            player: number;
            x: number;
            y: number;
            task: string;
          }[]
        )
          .filter(
            (a) =>
              a.kind === "General" || a.kind === "Castle" || a.player === 1,
          )
          .map(({ kind, player, x, y, task }) => ({
            kind,
            player,
            x,
            y,
            task,
          })),
      }))
      .then((sample) => samples.push(sample))
      .catch(() => undefined);
  }, 1_000);
  try {
    await expect(async () => {
      const actors = JSON.parse(
        (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
      ) as { kind: string; x: number; y: number }[];
      const castle = actors.find((a) => a.kind === "Castle");
      if (!castle) throw new Error("Castle has not rendered");
      await page.mouse.click(castle.x, castle.y + 2);
      await expect(page.locator("#vassal-panel")).toBeVisible({
        timeout: 1_000,
      });
    }).toPass({ timeout: 20_000 });
    const generalPosition = async () => {
      const actors = JSON.parse(
        (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
      ) as { kind: string; x: number; y: number }[];
      const general = actors.find((a) => a.kind === "General");
      if (!general) throw new Error("General has not rendered");
      return general;
    };
    const home = await generalPosition();
    await expect(page.locator("#vassal-status")).toContainText("UNDER ATTACK", {
      timeout: 180_000,
    });
    await expect(page.locator("#vassal-status")).toContainText(
      "1 General(s) responding",
    );
    // The Vassal's walls make attackers path around closed gates, so the
    // General chases them along a long route. He has marched out once he is
    // far from home on screen, or has left the camera's view entirely.
    await expect(async () => {
      const general = await generalPosition().catch(() => undefined);
      if (!general) return;
      expect(
        Math.hypot(general.x - home.x, general.y - home.y),
      ).toBeGreaterThan(100);
    }).toPass({ timeout: 20_000 });
    await expect(page.locator("#vassal-status")).toContainText(
      "holding territory",
      { timeout: 150_000 },
    );
    await expect(async () => {
      const general = await generalPosition();
      expect(Math.abs(general.x - home.x)).toBeLessThan(4);
      expect(Math.abs(general.y - home.y)).toBeLessThan(4);
    }).toPass({ timeout: 90_000 });
  } finally {
    clearInterval(timer);
    await testInfo.attach("vassal-match-observations", {
      body: JSON.stringify(samples),
      contentType: "application/json",
    });
  }
});
