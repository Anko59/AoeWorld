import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { patrolSelectionOrder } from "../../wire/handshake.js";
import { fiveVillagerFixture } from "../fixtures/village.js";

const stopOrder = 16;
const patrolOrder = 40;

async function selection(page: Page, kind: string, group: boolean) {
  const orders: Buffer[] = [];
  await gameAssets(page);
  await fiveVillagerFixture(
    page,
    (bytes) => {
      if (
        [2, stopOrder, 21, 29, 32, patrolOrder, patrolSelectionOrder].includes(
          bytes[0] ?? -1,
        )
      )
        orders.push(bytes);
    },
    () => 0,
    false,
    true,
    kind === "General" ? 23 : 13,
  );
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30000,
  });
  const canvas = page.locator("#scene");
  await expect.poll(() => canvas.getAttribute("data-actors")).toContain(kind);
  const actor = await canvas.evaluate(
    (canvas, kind) =>
      (
        JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
          kind: string;
          x: number;
          y: number;
        }[]
      ).find((actor) => actor.kind === kind),
    kind,
  );
  if (!actor) throw new Error(`${kind} fixture missing`);
  if (group) await page.mouse.dblclick(actor.x, actor.y);
  else await page.mouse.click(actor.x, actor.y);
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-count",
    group ? "5" : "1",
  );
  return orders;
}

test("Stop cancels patrol placement before the next attack-move", async ({
  page,
}) => {
  const orders = await selection(page, "LightCavalry", true);
  const canvas = page.locator("#scene");
  await page.locator("#patrol-units").click();
  await expect(canvas).toHaveAttribute("data-order-mode", "patrol");
  await page.locator("#stop-units").click();
  await expect(canvas).toHaveAttribute("data-order-mode", "");
  await page.mouse.click(1100, 200, { button: "right" });
  await expect
    .poll(() => orders.map((order) => order[0]))
    .toEqual([stopOrder, 29]);
  expect(orders[1]?.subarray(-2)).toEqual(Buffer.from([0, 0]));

  await page.locator("#attack-move-units").click();
  await page.mouse.click(1100, 200, { button: "right" });
  await expect.poll(() => orders.length).toBe(3);
  expect(orders[2]?.subarray(-2)).toEqual(Buffer.from([0, 1]));
});

test("Shift-right-click queues the selected General's next army destination", async ({
  page,
}) => {
  const orders = await selection(page, "General", false);
  await page.mouse.click(1100, 200, { button: "right" });
  await expect.poll(() => orders.length).toBe(1);
  expect(orders[0]?.[0]).toBe(2);
  await page.keyboard.down("Shift");
  await page.mouse.click(1150, 220, { button: "right" });
  await page.keyboard.up("Shift");
  await expect.poll(() => orders.length).toBe(2);
  expect(orders[1]?.[0]).toBe(21);
  expect(orders[1]?.[2]).toBe(orders[0]?.[2]);
});
