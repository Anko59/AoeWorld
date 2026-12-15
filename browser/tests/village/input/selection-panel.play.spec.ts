import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { building, inputFixture, screen } from "./fixture.js";

const token = (page: Page, id: number) =>
  page.locator(`#selected-icons .unit-token[data-unit-id="${id}"]`);
test("building portraits keep building selection when narrowing a group", async ({
  page,
}, info) => {
  test.setTimeout(90_000);
  await inputFixture(
    page,
    info.project.name === "webgpu" ? "webgpu" : "webgl2",
    [building(20, 1, 8190, 8187, 2), building(21, 1, 8194, 8188, 2)],
  );
  const house = screen(8191, 8188);
  await page.mouse.dblclick(house.x, house.y);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "2");
  await token(page, 20).click({ modifiers: ["Shift"] });
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "1");
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "House",
  );
  await expect
    .poll(() =>
      page.locator("#scene").evaluate((el) =>
        (
          JSON.parse(el.getAttribute("data-actors") ?? "[]") as {
            id: number;
            selected: boolean;
          }[]
        )
          .filter((a) => a.selected)
          .map((a) => a.id),
      ),
    )
    .toEqual([21]);
  await page.screenshot({
    path: `../.cache/showcase/building-portrait-${info.project.name}.png`,
  });
});

test("Enter on a unit portrait narrows the group", async ({ page }, info) => {
  await inputFixture(
    page,
    info.project.name === "webgpu" ? "webgpu" : "webgl2",
  );
  await page.mouse.move(600, 330);
  await page.mouse.down();
  await page.mouse.move(760, 500, { steps: 3 });
  await page.mouse.up();
  const selection = page.locator("#selection");
  await expect(selection).toHaveAttribute("data-count", "3");
  // Villager groups show job tiles in Overview (#2000); portraits are Details.
  await page.getByRole("tab", { name: "Details" }).click();
  await token(page, 3).press("Enter");
  await expect(selection).toHaveAttribute("data-count", "1");
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  await expect(page.locator("#selected-icons .unit-token")).toHaveCount(0);
});
