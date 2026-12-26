import { expect, type Page } from "@playwright/test";

/** The test servers' admin secret (crates/harness/src/e2e/servers.rs). */
export const ADMIN_SECRET = "browser-tests-admin-secret";

/** Gives this browser the admin panel's cookie. */
export async function administer(page: Page) {
  const answer = await page.request.post("/admin/session", {
    data: { secret: ADMIN_SECRET },
  });
  expect(answer.status()).toBe(204);
}
