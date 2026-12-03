import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { inputFixture, selectWorker } from "../input/fixture.js";

test("unchanged command panels retain their DOM and selection contents", async ({
  page,
}, info) => {
  await inputFixture(
    page,
    info.project.name === "webgpu" ? "webgpu" : "webgl2",
  );
  await selectWorker(page);
  const result = await page.evaluate(async () => {
    const api = window as unknown as {
      aoeInterface: { numeric: (values: Float64Array, status: string) => void };
      aoeBuildings: { update: (values: Float64Array) => void };
    };
    let numeric: [Float64Array, string] | undefined,
      buildings: Float64Array | undefined;
    const originalNumeric = api.aoeInterface.numeric,
      originalBuildings = api.aoeBuildings.update;
    try {
      api.aoeInterface.numeric = (values, status) => {
        numeric = [values.slice(), status];
        originalNumeric(values, status);
      };
      api.aoeBuildings.update = (values) => {
        buildings = values.slice();
        originalBuildings(values);
      };
      await new Promise<void>((resolve) => {
        const wait = () =>
          numeric && buildings ? resolve() : requestAnimationFrame(wait);
        wait();
      });
      const panel = document.getElementById("bottom-panel");
      if (!panel || !numeric || !buildings)
        throw new Error("HUD snapshot missing");
      const before = panel.innerHTML;
      const observer = new MutationObserver(() => {});
      observer.observe(panel, {
        subtree: true,
        attributes: true,
        characterData: true,
        childList: true,
      });
      originalNumeric(...numeric);
      originalBuildings(buildings);
      const changes = observer.takeRecords().map((record) => ({
        id: (record.target as Element).id,
        attribute: record.attributeName,
        type: record.type,
      }));
      observer.disconnect();
      return { before, after: panel.innerHTML, changes };
    } finally {
      api.aoeInterface.numeric = originalNumeric;
      api.aoeBuildings.update = originalBuildings;
    }
  });
  expect(result.after).toBe(result.before);
  expect(result.changes).toEqual([]);
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  // A changed selection must still refresh the same retained panel.
  await page.keyboard.press("Escape");
  await expect(page.locator("#selection-content")).toBeHidden();
});
