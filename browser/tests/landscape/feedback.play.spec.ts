import { gameplayVersion } from "../wire/handshake.js";
import { expect, type Page, type WebSocketRoute } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { syntheticChunk } from "../synthetic-map.js";
import { scoutCombat } from "../wire/combat.js";

// Browser feedback only: synthetic immutable terrain and server messages do not
// qualify real geographic maps, simulation behavior or hardware performance.
const hash = "02".repeat(32);
const tree = [8194, 8192] as const;
const treeId = tree[1] * 524288 + tree[0] * 2;

function unsigned(value: number): number[] {
  const bytes: number[] = [];
  do {
    const digit = value % 128;
    value = Math.floor(value / 128);
    bytes.push(digit + (value ? 128 : 0));
  } while (value);
  return bytes;
}

function readUnsigned(bytes: Buffer, offset = 1) {
  let value = 0;
  let scale = 1;
  for (; offset < bytes.length; offset++) {
    const byte = bytes[offset] ?? 0;
    value += (byte & 127) * scale;
    if (byte < 128) return { value, next: offset + 1 };
    scale *= 128;
  }
  throw new Error("Incomplete synthetic wire integer");
}

function chunkWithTree(x: number, y: number) {
  const chunk = syntheticChunk(x, y);
  if (x !== 256 || y !== 256) return chunk;
  const planted = syntheticChunk(
    x,
    y,
    (tx, ty) => tx === tree[0] && ty === tree[1],
  );
  const bytes = Buffer.from(chunk.payload_hex, "hex");
  bytes.writeUInt16LE(1, 3);
  // Preserve the existing open/water terrain fixture; add its one wood node.
  const resource = Buffer.from(planted.payload_hex, "hex").subarray(
    7 + 1024 * 35,
  );
  return {
    ...chunk,
    payload_hex: Buffer.concat([bytes, resource]).toString("hex"),
  };
}

async function feedbackWorld(
  page: Page,
  size = 16384,
  start = 8192.5,
  maximumHeight = 2,
) {
  await gameAssets(page);
  let active: WebSocketRoute | undefined;
  let revision = 0;
  let result = 6; // RejectedInvalidDestination, the server's resource-blocked result.
  const orders: number[] = [];
  const position = unsigned(start * 1024 * 2);
  await page.routeWebSocket("**/game/ws", (socket) => {
    active = socket;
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
            ...Array<number>(32).fill(2),
            0,
            ...unsigned(size * 2),
            ...unsigned(size * 2),
            ...unsigned(1024),
            20,
            1,
            ...Array<number>(24).fill(1),
          ]),
        );
      }
      if (bytes[0] === 1) {
        revision = readUnsigned(bytes).value;
        socket.send(disabledFog(unsigned(revision)));
        socket.send(
          Buffer.from([
            1,
            ...unsigned(revision),
            0,
            1,
            1,
            0,
            ...position,
            ...position,
            0,
            0,
            4,
            1, // Scout
            0, // Idle
            0, // No carried resource
            0, // No gathering job
            ...scoutCombat,
            0, // Players
            0, // Buildings
          ]),
        );
        socket.send(Buffer.from([5, ...unsigned(revision), 0, 0, 0, 0]));
      }
      if (bytes[0] === 2) {
        const sequence = readUnsigned(bytes).value;
        orders.push(sequence);
        socket.send(Buffer.from([3, ...unsigned(sequence), result, 0]));
      }
    });
  });
  await page.route(`**/maps/${hash}/height-bounds`, (route) =>
    route.fulfill({
      json: {
        content_hash: hash,
        minimum_height_level: 0,
        maximum_height_level: maximumHeight,
      },
    }),
  );
  await page.route(`**/maps/${hash}/chunks/*/*`, (route) => {
    const [x = 0, y = 0] = route
      .request()
      .url()
      .split("/")
      .slice(-2)
      .map(Number);
    return route.fulfill({ json: chunkWithTree(x, y) });
  });
  return {
    orders,
    rejectWith(value: number) {
      result = value;
    },
    deplete() {
      if (!active || revision === 0)
        throw new Error("No subscribed controller");
      active.send(
        Buffer.from([
          5,
          ...unsigned(revision),
          1,
          0,
          1,
          1,
          ...unsigned(treeId),
          0,
          0, // Current ResourceState snapshot-page option (None).
        ]),
      );
    },
  };
}

async function loadedWorld(page: Page) {
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-assets",
    "aoe2-local",
  );
  await expect
    .poll(async () => {
      await page
        .getByRole("button", { name: "Center on primary unit" })
        .click();
      return page.locator("#world-position").innerText();
    })
    .toBe("8192.5, 8192.5");
  const canvas = page.locator("#scene");
  const box = await canvas.boundingBox();
  if (!box) throw new Error("Missing play canvas");
  const center = { x: box.width / 2, y: box.height / 2 };
  await canvas.hover({ position: center });
  await expect(page.locator("#tile-inspection")).toContainText(
    "tile 8192, 8192:",
  );
  await expect(page.locator("#tile-inspection")).toContainText("passable");
  return { canvas, center, target: { x: center.x + 128, y: center.y + 64 } };
}

test("other order rejections use a plain sentence without a tree explanation", async ({
  page,
}) => {
  const world = await feedbackWorld(page);
  const { canvas, center } = await loadedWorld(page);
  await canvas.click({ position: center });
  for (const reason of [1, 2, 3, 4, 5, 6, 7, 8]) {
    world.rejectWith(reason);
    await canvas.click({
      position: { x: center.x + 64, y: center.y + 32 },
      button: "right",
    });
    await expect.poll(() => world.orders.length).toBe(reason);
    await expect(page.locator("#connection")).toHaveText(
      /^[A-Z][^\r\n]{1,119}[.!]$/,
    );
    await expect(page.locator("#connection")).not.toContainText(
      /tree|Rejected[A-Z]|CommandResult|JsValue/,
    );
  }
});

test("new terrain failure replaces an old rejection and recovery stays connected", async ({
  page,
}) => {
  const world = await feedbackWorld(page);
  const { canvas, center, target } = await loadedWorld(page);
  await canvas.click({ position: center });
  await canvas.click({ position: target, button: "right" });
  await expect(page.locator("#connection")).toHaveText(
    "Cannot move there: a tree is in the way.",
  );
  let failedUrl = "";
  let retries = 0;
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route(`**/maps/${hash}/chunks/*/*`, async (route) => {
    const url = route.request().url();
    const [x = 0, y = 0] = url.split("/").slice(-2).map(Number);
    if (x >= 350) {
      if (!failedUrl) {
        failedUrl = url;
        await route.abort("failed");
        return;
      }
      if (url === failedUrl) retries++;
      await held;
    }
    await route.fulfill({ json: chunkWithTree(x, y) });
  });
  try {
    await page.getByRole("button", { name: "Show whole map" }).click();
    const box = await page.locator("#minimap-map").boundingBox();
    if (!box) throw new Error("Missing minimap");
    const side = Math.min(box.width, box.height);
    await page.mouse.click(
      box.x + (box.width - side) / 2 + side * 0.75,
      box.y + (box.height - side) / 2 + side * 0.5,
    );
    await page.getByRole("button", { name: "Close map overview" }).click();
    await expect(page.locator("#connection")).toHaveText(
      "Some terrain could not be loaded; retrying.",
    );
    await expect.poll(() => retries, { timeout: 15000 }).toBe(1);
    // The affected chunk is still pending; no newer order or socket reconnect
    // may be needed to replace the rejection or clear the recovered warning.
    await expect(page.locator("#connection")).toHaveText(
      "Some terrain could not be loaded; retrying.",
    );
    expect(world.orders).toHaveLength(1);
    release();
    await expect(page.locator("#connection")).toHaveText("connected");
    expect(world.orders).toHaveLength(1);
  } finally {
    release();
  }
});
import { disabledFog } from "../wire/fog.js";
