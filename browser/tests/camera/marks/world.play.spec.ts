import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { postcardFields } from "../../wire/combat.js";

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
