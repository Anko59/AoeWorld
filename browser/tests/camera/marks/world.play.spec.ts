import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { postcardFields } from "../../wire/combat.js";
import { stillMap, type Still } from "../still-map.js";

test("the starting village stays on the minimap outside the subscription", async ({
  page,
  request,
}) => {
  await gameAssets(page);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  let reports = 0;
  let away = false;
  let empty = false;
  await page.routeWebSocket("**/game/ws", (socket) => {
    const server = socket.connectToServer();
    socket.onMessage((data) => {
      if (typeof data !== "string" && data[0] === 1) {
        // Positive tile coordinates are zigzag encoded. The start is 8192.
        const [, , left = 0] = postcardFields(data, 6);
        away = left / 2 > 9000;
      }
      server.send(data);
    });
    server.onMessage((data) => {
      if (typeof data !== "string") {
        if (data[0] === 17) reports++;
        // Small economies keep owned actors even offscreen. Simulate a
        // spatial-only population by emptying the distant detail snapshot.
        if (away && data[0] === 1) {
          // Preserve tag, revision and tick, including multi-byte varints.
          let end = 1;
          for (let field = 0; field < 2; field++) {
            while ((data[end++] ?? 0) >= 128) continue;
          }
          socket.send(Buffer.from([...data.subarray(0, end), 0, 0, 0]));
          empty = true;
          return;
        }
        if (empty && data[0] === 2) return;
      }
      socket.send(data);
    });
  });
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect.poll(() => reports).toBeGreaterThan(0);
  const map = page.locator("#minimap-map");
  const capture = () =>
    map.evaluate((svg) => ({
      dots: svg.querySelector("#minimap-entities")?.innerHTML,
      paths: svg.querySelector("#minimap-marks")?.innerHTML,
    }));
  const home = await capture();
  expect(home.dots).toMatch(/data-units="[1-9]/);
  expect(home.dots).toMatch(/data-buildings="[1-9]/);
  expect(home.paths).toContain("<path");
  const box = await map.boundingBox();
  if (!box) throw new Error("Missing minimap");
  await page.mouse.click(box.x + box.width / 2, box.y + box.height * 0.74);
  await expect.poll(() => empty).toBe(true);
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const module = await import("/pkg/aoe_client.js" as string);
        return JSON.parse(module.client_memory_snapshot()).units;
      }),
    )
    .toBe(0);
  const previous = reports;
  await expect.poll(() => reports).toBeGreaterThan(previous);
  await expect(page.locator("#connection")).toHaveText("connected");
  expect(await capture()).toEqual(home);
});

test("fine zoom follows resident units without duplicating their cell", async ({
  page,
}) => {
  await stillMap(page, "square");
  const result = await page.evaluate(() => {
    const still = Reflect.get(window, "still") as Still;
    const nav = Reflect.get(window, "aoeNavigation") as {
      minimap(records: Float64Array): void;
    };
    still.present(8192.5, 8192.5, 1, 16384);
    nav.minimap(new Float64Array([8, 8224, 8224, 0, 255, 1]));
    still.wheel(512);
    const count = () =>
      document.querySelectorAll("#minimap-entities .minimap-unit").length;
    still.actors([8, 8192.5, 8192.5, 0, 255]);
    const centred = count();
    const drawn = !!document.querySelector("#minimap-marks path");
    still.wheel(1 / 8);
    const nearby = count();
    still.actors([]);
    return { centred, drawn, nearby, fallback: count() };
  });
  expect(result).toEqual({ centred: 1, drawn: true, nearby: 1, fallback: 1 });
});

type ResidentMap = {
  actors(records: Float64Array, ids: Float64Array): void;
  minimap(records: Float64Array): void;
};

test("a partially resident town retains all six buildings and its keep", async ({
  page,
}) => {
  await stillMap(page, "square");
  const result = await page.evaluate(() => {
    const still = Reflect.get(window, "still") as Still;
    const nav = Reflect.get(window, "aoeNavigation") as ResidentMap;
    still.present(8224, 8224, 1, 16384);
    const ids = new Float64Array([7]);
    nav.actors(new Float64Array([1, 8225, 8226, 2, 255]), ids);
    nav.minimap(new Float64Array([1, 8224, 8224, 2, 255, 6]));
    still.wheel(4.1);
    const dots = document.querySelectorAll("#minimap-entities rect");
    return {
      buildings: [...dots].reduce(
        (sum, node) => sum + Number(node.getAttribute("data-buildings")),
        0,
      ),
      keep: !!document.querySelector("#minimap-marks [data-town]"),
    };
  });
  expect(result).toEqual({ buildings: 6, keep: true });
});

test("a resident crossing a cell leaves no phantom until the next report", async ({
  page,
}) => {
  await stillMap(page, "square");
  const result = await page.evaluate(() => {
    const still = Reflect.get(window, "still") as Still;
    const nav = Reflect.get(window, "aoeNavigation") as ResidentMap;
    still.present(8256.5, 8224.5, 1, 16384);
    const ids = new Float64Array([7]);
    const move = (x: number) =>
      nav.actors(new Float64Array([8, x, 8224.5, 0, 255]), ids);
    move(8255.5);
    nav.minimap(new Float64Array([8, 8224, 8224, 0, 255, 1]));
    still.wheel(64);
    move(8256.5);
    const dots = document.querySelectorAll("#minimap-entities .minimap-unit");
    return [...dots].map((dot) => {
      const box = (dot as SVGGraphicsElement).getBBox();
      return Math.round(box.x + box.width / 2);
    });
  });
  expect(result).toHaveLength(1);
  expect(Math.abs(Number(result[0]) - 128)).toBeLessThanOrEqual(1);
});
