import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { inputFixture } from "./fixture.js";

test("carry toggle tolerates unavailable storage and leaves text input alone", async ({
  page,
}, info) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(() => {
    for (const method of ["getItem", "setItem"]) {
      Object.defineProperty(Storage.prototype, method, {
        value() {
          throw new DOMException("Storage disabled", "SecurityError");
        },
        configurable: true,
      });
    }
  });
  const renderer = info.project.name === "webgpu" ? "webgpu" : "webgl2";
  await inputFixture(page, renderer, [], false, 0, undefined, {
    carried: true,
  });
  const toggle = page.locator("#carry-indicators");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("l");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#carried-loads .load-badge")).toBeVisible();
  await page.evaluate(() => {
    const input = document.createElement("input");
    input.id = "carry-text-input";
    document.body.append(input);
    input.focus();
  });
  await page.keyboard.press("l");
  await expect(page.locator("#carry-text-input")).toHaveValue("l");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  expect(errors).toEqual([]);
});
