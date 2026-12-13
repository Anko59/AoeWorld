import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("no headquarters panel offers the abstract offices dialog or its report", async ({
  page,
}) => {
  const report = await page.request.get("/match/offices/0");
  expect(report.status()).toBe(404);
  await page.goto("/");
  await expect(page.locator("#civic-offices-open")).toHaveCount(0);
  await expect(page.locator("#civic-offices")).toHaveCount(0);
});
