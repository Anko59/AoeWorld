import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("the far Trade quote uses the player's commission and the real recovery", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { RULES, quote } = await import(
      "/navigation/cockpit/trade.js" as string
    );
    return {
      seconds: RULES.recoverySeconds,
      plain: quote("sell", 100, 1, 100, 0, 3000).gold,
      guilds: quote("sell", 100, 1, 100, 0, 1500).gold,
      bought: quote("buy", 100, 1, 0, 115, 1500).lots,
    };
  });
  expect(read).toEqual({ seconds: 60, plain: 70, guilds: 85, bought: 1 });
});
