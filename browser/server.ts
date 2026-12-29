import { expect, test as base } from "@playwright/test";

// Auxiliary capture tools use their own servers and can deliberately exercise
// errors. The disposable game server always supplies its prepared landscape.
export const test = base.extend({
  page: async ({ page }, use) => {
    if (!process.env["AOE_E2E_LANDSCAPE_HASH"]) return use(page);
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.stack ?? error.message));
    page.on("requestfailed", (request) => {
      const error = request.failure()?.errorText;
      // Chromium cancels outstanding reads when navigating away.
      if (error === "net::ERR_ABORTED" && request.method() === "GET") return;
      errors.push(`${request.url()} ${error}`);
    });
    page.on("response", (response) => {
      if (response.status() < 400) return;
      const path = new URL(response.url()).pathname;
      if (
        response.status() === 404 &&
        response.headers()["x-fixture"] === "absent-pack"
      )
        return;
      errors.push(`${path} HTTP ${response.status()}`);
    });
    await use(page);
    expect(errors).toEqual([]);
  },
});
