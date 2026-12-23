import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";

type Report = {
  id: number;
  kind: string;
  x: number;
  y: number;
  label: string;
  at: number;
};

/** The reports module in a bare page: pure data, so no game is needed. */
async function bare(page: Page) {
  await page.route("**/reports-model", (route) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html>" }),
  );
  await page.goto("/reports-model");
}

test("reports come newest first, at most six pins, older ones fade after three minutes", async ({
  page,
}) => {
  await bare(page);
  const seen = await page.evaluate(async () => {
    const { createReports, PINS, KEEP } = await import(
      "/navigation/reports/model.js" as string
    );
    const model = createReports();
    // Eight reports, each kind a mile from the last so none merges.
    for (let index = 0; index < 8; index++) {
      model.add("lost", index * 1000, 0, `Town ${index}`, index * 1000);
    }
    const now = 8000;
    const all: Report[] = [...model.all(now)];
    const pins: Report[] = all.slice(0, PINS);
    const fresh = model.alpha(all[0], now);
    const old = model.alpha(all[0], now + 180_000);
    const gone = model.alpha(all[0], now + 400_000);
    for (let index = 0; index < 30; index++) {
      model.add("lost", 0, 1000 + index, "More", 9000 + index);
    }
    return {
      order: all.map((report) => report.label),
      pins: pins.length,
      fresh,
      old,
      gone,
      kept: model.all(9100).length,
      cap: KEEP,
    };
  });
  expect(seen.order[0]).toBe("Town 7");
  expect(seen.order.at(-1)).toBe("Town 0");
  expect(seen.pins).toBe(6);
  expect(seen.fresh).toBe(1);
  // Three minutes after its report a pin is still whole, then it dims.
  expect(seen.old).toBeLessThan(1);
  expect(seen.gone).toBeCloseTo(0.3, 5);
  expect(seen.kept).toBe(seen.cap);
});

test("one fight is one report and a named one is never replaced by a plain one", async ({
  page,
}) => {
  await bare(page);
  const seen = await page.evaluate(async () => {
    const { createReports } = await import(
      "/navigation/reports/model.js" as string
    );
    const model = createReports();
    model.add("attacked", 100, 100, "Your units attacked", 0, {
      generic: true,
    });
    model.add("attacked", 110, 100, "General attacked", 1000);
    model.add("attacked", 105, 100, "Your units attacked", 2000, {
      generic: true,
    });
    const merged: Report[] = [...model.all(2000)];
    // Far away, or long after, it is another fight.
    model.add("attacked", 900, 900, "Your units attacked", 3000, {
      generic: true,
    });
    model.add("attacked", 105, 100, "Your units attacked", 40_000, {
      generic: true,
    });
    return { merged, total: model.all(40_000).length };
  });
  expect(seen.merged).toHaveLength(1);
  expect(seen.merged[0]?.label).toBe("General attacked");
  expect(seen.total).toBe(3);
});

test("a contact is a sighting only when the client marks it a fighting unit at war with the viewer", async ({
  page,
}) => {
  await bare(page);
  const seen = await page.evaluate(async () => {
    const { initContacts } = await import("/navigation/contacts.js" as string);
    const sightings: number[][] = [];
    const contacts = initContacts(
      (x: number, y: number, fleet: boolean, n: number) =>
        sightings.push([x, y, Number(fleet), n]),
    );
    const HOSTILE = 0x10000;
    contacts.update(new Float64Array([9, 1, 1, 2 | HOSTILE]));
    await new Promise((resolve) => setTimeout(resolve, 5200));
    // An allied army and an enemy villager carry no mark; an enemy Galley does.
    contacts.update(
      new Float64Array([
        1,
        10,
        10,
        2,
        2,
        20,
        20,
        0,
        3,
        90,
        90,
        21 | HOSTILE,
        9,
        1,
        1,
        2 | HOSTILE,
      ]),
    );
    // The same enemy flickering out of sight and back is no news.
    contacts.update(
      new Float64Array([1, 10, 10, 2, 2, 20, 20, 0, 3, 90, 90, 21 | HOSTILE]),
    );
    contacts.update(
      new Float64Array([
        1,
        10,
        10,
        2,
        2,
        20,
        20,
        0,
        3,
        90,
        90,
        21 | HOSTILE,
        9,
        1,
        1,
        2 | HOSTILE,
      ]),
    );
    return sightings;
  });
  expect(seen).toEqual([[90, 90, 1, 1]]);
});

test("a man the camera left behind, or seen with the fog off, is no last sighting", async ({
  page,
}) => {
  await page.route("**/contacts-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.clock.install();
  await page.goto("/contacts-test");
  const start = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initContacts } = await import("/navigation/contacts.js");
    const contacts = initContacts();
    const seen = () => contacts.seen().map((c: { world: number[] }) => c.world);
    const men = [1, 10, 10, 0, 2, 90, 90, 0];
    // The stream moves to the first 50 tiles and loses both men.
    contacts.update(men, false, [0, 0, 100, 100]);
    contacts.update([], false, [0, 0, 50, 50]);
    const panned = seen();
    // The whole map in sight, and then the player's own view again: for a
    // moment the stream still holds men who were only seen without the fog.
    contacts.update(men, true, [0, 0, 100, 100]);
    contacts.update(men, false, [0, 0, 100, 100]);
    contacts.update([], false, [0, 0, 100, 100]);
    Object.assign(window, { contacts, men, seen });
    return [panned, seen()];
  });
  expect(start).toEqual([[[10, 10]], []]);
  await page.clock.fastForward(6000);
  const later = await page.evaluate(() => {
    const { contacts, men, seen } = window as unknown as {
      contacts: {
        update(men: number[], all: boolean, watched: number[]): void;
      };
      men: number[];
      seen(): number[][];
    };
    contacts.update(men, false, [0, 0, 100, 100]);
    contacts.update([], false, [0, 0, 100, 100]);
    return seen();
  });
  expect(later).toEqual([
    [10, 10],
    [90, 90],
  ]);
});

test("a whole-map view has no last sightings and leaves the player's own alone", async ({
  page,
}) => {
  await bare(page);
  const results = await page.evaluate(async () => {
    const { initContacts } = await import("/navigation/contacts.js" as string);
    const contacts = initContacts();
    const read = () =>
      contacts.seen().map((c: { world: number[] }) => c.world[0]);
    contacts.update([1, 10, 10, 0, 2, 20, 20, 0]);
    contacts.update([2, 20, 20, 0]);
    const before = read();
    // The whole map, then the camera leaves units 3 and 4 behind.
    contacts.update([2, 20, 20, 0, 3, 30, 30, 0, 4, 40, 40, 0], true);
    contacts.update([5, 50, 50, 0], true);
    const whole = read();
    contacts.update([2, 20, 20, 0], false);
    return [before, whole, read()];
  });
  expect(results).toEqual([[10], [], [10]]);
});
