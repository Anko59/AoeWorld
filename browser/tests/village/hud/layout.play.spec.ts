import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { select } from "../fixtures/actors.js";
import { freshHud } from "../fixtures/resources.js";

for (const selection of ["Villager", "TownCenter"]) {
  test(`${selection} HUD reuses frame geometry throughout the UI stage, including after resize`, async ({
    page,
    request,
  }) => {
    await gameAssets(page, true);
    expect(
      (await request.post("/maps/reset?scenario=feudal-economy")).status(),
    ).toBe(204);
    await page.goto("/?play=1#x=128&y=128&zoom=.8");
    await expect(page.locator("#connection")).toHaveText("connected");
    await freshHud(page);
    if (selection === "TownCenter") await page.keyboard.press("h");
    else await select(page, selection);
    await expect(page.locator("#selection")).toHaveAttribute(
      "data-kind",
      selection,
    );
    const records = await page.evaluate(async () => {
      const canvas = document.getElementById("scene");
      if (!(canvas instanceof HTMLCanvasElement))
        throw new Error("Canvas missing");
      const api = window as unknown as {
        aoeTelemetry: { mark: (section: number) => void };
        aoeInterface: {
          numeric: (values: Float64Array, status: string) => void;
        };
      };
      const numeric = api.aoeInterface.numeric,
        mark = api.aoeTelemetry.mark;
      const originalWidth = canvas.style.width;
      const restore: (() => void)[] = [];
      const rows: {
        before: { name: string; value: number }[];
        after: string[];
      }[] = [];
      let inFrame = false,
        inUi = false,
        written = false;
      let row: (typeof rows)[number] = { before: [], after: [] };
      try {
        for (const name of ["clientWidth", "clientHeight"]) {
          const own = Object.getOwnPropertyDescriptor(canvas, name);
          const getter = Object.getOwnPropertyDescriptor(
            Element.prototype,
            name,
          )?.get;
          if (!getter) throw new Error(`Missing ${name} getter`);
          Object.defineProperty(canvas, name, {
            configurable: true,
            get() {
              const value = getter.call(canvas) as number;
              if (inFrame) {
                if (inUi) row.after.push(name);
                else row.before.push({ name, value });
              }
              return value;
            },
          });
          restore.push(() =>
            own
              ? Object.defineProperty(canvas, name, own)
              : Reflect.deleteProperty(canvas, name),
          );
        }
        await new Promise<void>((resolve) => {
          api.aoeInterface.numeric = (values, status) => {
            numeric(values, status);
            written = true;
          };
          api.aoeTelemetry.mark = (section) => {
            if (section === 0) {
              inFrame = true;
              inUi = false;
              written = false;
              row = { before: [], after: [] };
            }
            if (section === 12) inUi = true;
            mark(section);
            if (section === 19) {
              inFrame = false;
              if (written) {
                rows.push(row);
                if (rows.length === 2) canvas.style.width = "50vw";
                if (rows.length === 4) resolve();
              }
            }
          };
        });
        return rows;
      } finally {
        inFrame = false;
        api.aoeInterface.numeric = numeric;
        api.aoeTelemetry.mark = mark;
        for (const reset of restore) reset();
        canvas.style.width = originalWidth;
      }
    });
    expect(records).toHaveLength(4);
    for (const row of records) {
      expect(row.before.map((read) => read.name)).toEqual(
        expect.arrayContaining(["clientWidth", "clientHeight"]),
      );
      expect(row.after).toEqual([]);
    }
    const widths = records.map(
      (row) => row.before.find((read) => read.name === "clientWidth")?.value,
    );
    expect(widths[0]).toBeGreaterThan(0);
    expect(widths[3]).toBeLessThan(widths[0] ?? 0);
  });
}
