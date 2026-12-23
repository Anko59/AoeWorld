import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { postcardFields } from "../../wire/combat.js";
import { viewMoved } from "../../wire/handshake.js";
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
        // spatial-only population: the answer to the distant view, which
        // only says what came into it and what left it, becomes an empty
        // snapshot.
        if (away && (data[0] === 1 || data[0] === viewMoved)) {
          // Both start with a revision and a tick, multi-byte varints.
          let end = 1;
          for (let field = 0; field < 2; field++) {
            while ((data[end++] ?? 0) >= 128) continue;
          }
          socket.send(Buffer.from([1, ...data.subarray(1, end), 0, 0, 0]));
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

test("at 4× and above only resident units and buildings appear", async ({
  page,
}) => {
  await stillMap(page, "square");
  const result = await page.evaluate(() => {
    const still = Reflect.get(window, "still") as Still;
    const nav = Reflect.get(window, "aoeNavigation") as {
      minimap(records: Float64Array): void;
    };
    still.present(1000, 1000);
    const dots = () =>
      [...document.querySelectorAll("#minimap-entities rect")].map((dot) => [
        Number(dot.getAttribute("data-units")),
        Number(dot.getAttribute("data-buildings")),
      ]);
    const keep = () => !!document.querySelector("#minimap-marks [data-town]");
    still.actors([8, 950, 950, 0, 255, 8, 1050, 1050, 0, 255]);
    const pending = dots();
    nav.minimap(
      Float64Array.of(9, 1000, 1000, 0, 255, 5, 1, 1000, 1000, 1, 1, 1),
    );
    const split = { dots: dots(), keep: keep() };
    still.wheel(4);
    const boundary = dots();
    nav.minimap(Float64Array.of(9, 1000, 1000, 0, 255, 6));
    still.wheel(2);
    still.actors([8, 950, 950, 0, 255, 9, 1050, 1050, 0, 255]);
    const fine = { dots: dots(), keep: keep() };
    still.actors([]);
    const empty = {
      dots: dots(),
      marks: !!document.querySelector("#minimap-marks path"),
    };
    still.wheel(1 / 8);
    return { pending, split, boundary, fine, empty, restored: keep() };
  });
  expect(result).toEqual({
    pending: [],
    split: { dots: [[0, 6]], keep: false },
    boundary: [
      [1, 0],
      [1, 0],
    ],
    fine: {
      dots: [
        [1, 0],
        [0, 1],
      ],
      keep: false,
    },
    empty: { dots: [], marks: false },
    restored: true,
  });
});
