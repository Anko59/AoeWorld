import { expect, type Page } from "@playwright/test";

export async function setup(page: Page) {
  await page.goto("/?skipIntro=1");
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: "Game Setup" })).toBeVisible();
  await expect(page.locator("#connection")).toHaveText("connected");
}

/** A completed map job for the prepared fixture map. */
export async function completedJob(page: Page, hash: string) {
  await page.route("**/maps/jobs", async (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: [] });
    await route.fulfill({ json: { id: 71 } });
  });
  await page.route("**/maps/jobs/71", (route) =>
    route.fulfill({
      json: {
        id: 71,
        state: "completed",
        content_hash: hash,
        stage: "completed",
      },
    }),
  );
}
