import { readFile } from "node:fs/promises";
import { expect, type Page, type WebSocketRoute } from "@playwright/test";
import { fallbackTest as test, forceWebGl } from "../rendering/backends.js";
import {
  darkAgeState,
  playerEconomyTail,
  townCenterState,
} from "../wire/buildings.js";
import { scoutCombat } from "../wire/combat.js";
import { disabledFog } from "../wire/fog.js";
import { gameplayVersion } from "../wire/handshake.js";
import { position, uint } from "../village/input/fixture.js";

const map = "9ab6350ad6e7511b90ae4ff7117376524e3ecc699a258dd0c39e0fa51a465a17";
const town = [333, 191] as const;
const lanes = [2.25, 2.5, -2.25];
// The source ramp at y = 193.25 runs from level 2 to 4 beside the hall.
// Script only gameplay messages. Terrain chunks and art come from the server.
const hall = [
  1,
  0,
  0,
  ...uint((town[0] - 2) * 2),
  ...uint((town[1] - 2) * 2),
  ...uint((town[0] + 2) * 2),
  ...uint((town[1] + 2) * 2),
  ...townCenterState,
];

function scouts(progress: number, moving: boolean): number[] {
  return lanes.flatMap((lane, id) => [
    10 + id,
    0,
    ...position(
      town[0] - 2 + Math.min(64, progress + id * 9) / 16,
      town[1] + lane,
    ),
    Number(moving),
    0,
    0,
    1,
    Number(moving),
    0,
    0,
    ...scoutCombat,
  ]);
}

async function present(page: Page) {
  let connected: { socket: WebSocketRoute; revision: number[] } | undefined;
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
            1,
            ...Buffer.from(map, "hex"),
            0,
            ...uint(500 * 2),
            ...uint(500 * 2),
            ...uint(1024),
            10,
            10,
            ...Array<number>(24).fill(1),
          ]),
        );
      }
      if (bytes[0] !== 1) return;
      const revision: number[] = [];
      for (const byte of bytes.subarray(1)) {
        revision.push(byte);
        if (byte < 128) break;
      }
      connected = { socket, revision };
      socket.send(
        Buffer.from([
          1,
          ...revision,
          0,
          lanes.length,
          ...scouts(0, false),
          1,
          0,
          ...uint(200),
          ...uint(200),
          100,
          ...uint(200),
          lanes.length,
          5,
          ...darkAgeState,
          ...playerEconomyTail,
          1,
          ...hall,
        ]),
      );
      socket.send(disabledFog(revision));
    });
  });
  return (
    tick: number,
    progress: number,
    moving: boolean,
    destroy: boolean,
  ) => {
    if (!connected) throw new Error("No gameplay subscription");
    const { socket, revision } = connected;
    socket.send(
      Buffer.from([
        2,
        ...revision,
        ...uint(tick),
        lanes.length,
        ...scouts(progress, moving),
        0,
        0,
        0,
        ...(destroy ? [1, 1] : [0]),
      ]),
    );
  };
}

test("scouts cross source terrain past a standing hall and its rubble", async ({
  browser,
}, info) => {
  const url = await readFile("../.cache/depth/proof-url", "utf8").catch(
    () => "",
  );
  test.skip(
    !url.trim() || info.project.name !== "webgpu",
    "Explicit local source-map proof",
  );
  test.setTimeout(120_000);
  const base = new URL(url.trim());
  expect(base.hostname).toBe("127.0.0.1");
  const context = await browser.newContext({
    viewport: { width: 1280, height: 720 },
    recordVideo: {
      dir: "../.cache/depth/",
      size: { width: 1280, height: 720 },
    },
  });
  try {
    const page = await context.newPage();
    const video = page.video();
    if (!video) throw new Error("The hill crossing did not start recording");
    await forceWebGl(page);
    const advance = await present(page);
    await page.goto(
      new URL("?play=1#x=334&y=192&zoom=1.7&renderer=webgl2", base).href,
    );
    await expect(page.locator("#connection")).toHaveText("connected", {
      timeout: 60_000,
    });
    await expect(page.locator("#playground")).toHaveAttribute(
      "data-renderer",
      "webgl2",
    );
    const scene = page.locator("#scene");
    await expect(scene).toHaveAttribute("data-village-art", "native");
    await expect(page.locator("#minimap")).toHaveAttribute(
      "data-map-hash",
      map,
    );
    await expect(scene).toHaveAttribute("data-chunks-pending", "0", {
      timeout: 30_000,
    });
    await expect(scene).toHaveAttribute("data-chunks-failed", "0");
    await expect(scene).toHaveAttribute("data-actors", /"kind":"Scout"/);
    await expect(scene).toHaveAttribute("data-actors", /"kind":"TownCenter"/);
    const standing = await scene.getAttribute("data-actors");
    // The native hall takes about 8.3 seconds to collapse. Give the scouts
    // time to cross in the three-second rubble phase after the collapse.
    for (let tick = 1; tick <= 166; tick++) {
      const progress =
        tick <= 53
          ? Math.floor((tick * 64) / 53)
          : Math.min(64, Math.floor(((166 - tick) * 64) / 26));
      advance(tick, progress, tick <= 53 || tick >= 140, tick === 54);
      await new Promise<void>((resolve) => setTimeout(resolve, 100));
      if (tick === 45)
        expect(await scene.getAttribute("data-actors")).not.toBe(standing);
      if (tick === 149)
        await expect(scene).not.toHaveAttribute(
          "data-actors",
          /"kind":"TownCenter"/,
        );
    }
    await page.close();
    await video.saveAs("../.cache/depth/crossing.webm");
  } finally {
    await context.close();
  }
});
