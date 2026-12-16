import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { gameplayVersion } from "../../wire/handshake.js";
import {
  darkAgeState,
  playerEconomyTail,
  townCenterState,
} from "../../wire/buildings.js";
import { scoutCombat, villagerCombat } from "../../wire/combat.js";
import { fogState } from "../../wire/fog.js";

function jobsUint(value: number): number[] {
  const bytes: number[] = [];
  do {
    const digit = value % 128;
    value = Math.floor(value / 128);
    bytes.push(digit + (value ? 128 : 0));
  } while (value);
  return bytes;
}

// Six villagers in a static snapshot (#2000): three gathering wood (resource
// kind 1), two gathering food (kind 0), one idle, plus a scout and the Town
// Center the HUD needs. Unit encoding follows fixtures/worker.ts.
async function villagerJobsFixture(page: Page) {
  await page.routeWebSocket("**/game/ws", (socket) => {
    socket.onMessage((message) => {
      const bytes =
        typeof message === "string" ? Buffer.from(message) : message;
      if (bytes[0] === 0) {
        socket.send(
          Buffer.from([
            0,
            gameplayVersion,
            1,
            0,
            0,
            ...jobsUint(32768),
            ...jobsUint(32768),
            ...jobsUint(1024),
            20,
            0,
            ...Array<number>(24).fill(1),
          ]),
        );
      }
      if (bytes[0] !== 1) return;
      let revision = 0,
        scale = 1;
      for (const byte of bytes.subarray(1)) {
        revision += (byte & 127) * scale;
        if (byte < 128) break;
        scale *= 128;
      }
      const unit = (
        id: number,
        x: number,
        y: number,
        kind: number,
        task: number,
        gathering?: number,
      ) => [
        id,
        0,
        ...jobsUint(x * 2048),
        ...jobsUint(y * 2048),
        0,
        0,
        0,
        kind,
        task,
        0,
        ...(gathering === undefined ? [0] : [1, gathering]),
        ...(kind === 1 ? scoutCombat : villagerCombat),
      ];
      socket.send(
        Buffer.from([
          1,
          ...jobsUint(revision),
          0,
          ...jobsUint(7),
          ...unit(0, 8195.5, 8190.5, 1, 0),
          ...unit(2, 8191.5, 8192.5, 0, 2, 1),
          ...unit(3, 8192.5, 8193.5, 0, 2, 1),
          ...unit(4, 8193.5, 8192.5, 0, 2, 1),
          ...unit(5, 8192.5, 8191.5, 0, 2, 0),
          ...unit(6, 8194.5, 8194.5, 0, 2, 0),
          ...unit(7, 8190.5, 8194.5, 0, 0),
          1,
          0,
          ...jobsUint(200),
          ...jobsUint(200),
          100,
          ...jobsUint(200),
          6,
          10,
          ...darkAgeState,
          ...playerEconomyTail,
          ...jobsUint(1),
          1,
          0,
          0,
          ...jobsUint(8190 * 2),
          ...jobsUint(8190 * 2),
          ...jobsUint(8194 * 2),
          ...jobsUint(8194 * 2),
          ...townCenterState,
        ]),
      );
      socket.send(fogState(jobsUint, revision, 0, [0, 0, 1, 1], [], [], true));
    });
  });
}

test("villager job tiles count each job and clicking one selects its villagers", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await gameAssets(page);
  await villagerJobsFixture(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  const ownVillagers = () =>
    page.locator("#scene").evaluate((el) =>
      (
        JSON.parse(el.getAttribute("data-actors") ?? "[]") as {
          kind: string;
          owned: boolean;
          x: number;
          y: number;
        }[]
      ).filter((a) => a.kind === "Villager" && a.owned),
    );
  // The first snapshot can arrive after "connected": wait for all six.
  await expect
    .poll(async () => (await ownVillagers()).length, { timeout: 20_000 })
    .toBe(6);
  const villagers = await ownVillagers();
  // Double-clicking a villager selects its kind nearby, as in art.play.spec.ts.
  const first = villagers[0];
  if (!first) throw new Error("Villager missing");
  await page.mouse.dblclick(first.x, first.y);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "6");

  const tile = (job: string) => page.locator(`.job-tile[data-job="${job}"]`);
  await expect(tile("wood").locator("b")).toHaveText("3");
  await expect(tile("food").locator("b")).toHaveText("2");
  await expect(tile("idle").locator("b")).toHaveText("1");
  await expect(tile("idle")).toHaveClass(/warn/);
  await expect(tile("gold")).toHaveCount(0);

  await tile("wood").click();
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "3");
  await expect(tile("wood").locator("b")).toHaveText("3");
  await expect(tile("food")).toHaveCount(0);
});
