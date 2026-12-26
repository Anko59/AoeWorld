import { type Page, type WebSocketRoute } from "@playwright/test";
import { inputFixture, sint, uint } from "../input/fixture.js";
import { gameAssets } from "../../game-assets.js";
import { playerEconomyTail } from "../../wire/buildings.js";
import { nativeMenuArt } from "../fixtures/native-menu.js";

export type ProductionBuilding = {
  id: number;
  kind: number;
  x: number;
  y: number;
  player?: number;
  complete?: boolean;
  occupied?: boolean;
  constructionProgress?: number;
  queue?: number[];
  progress?: number;
  production?: ({ id: number; unit: number } | { id: number; tech: number })[];
};
export function productionBuilding(b: ProductionBuilding) {
  const side =
    b.kind === 24
      ? 5
      : [0, 16, 18].includes(b.kind)
        ? 4
        : [2, 4].includes(b.kind)
          ? 2
          : 3;
  const queue =
    b.production ??
    (b.queue ?? []).map((unit, index) => ({ id: index + 1, unit }));
  return [
    b.id,
    b.player ?? 0,
    b.kind,
    ...sint(b.x),
    ...sint(b.y),
    ...sint(b.x + side),
    ...sint(b.y + side),
    b.complete === false ? 0 : 1,
    ...uint(b.complete === false ? (b.constructionProgress ?? 200) : 1000),
    ...uint(1000),
    ...uint(1000),
    8,
    0,
    queue.length,
    ...queue.flatMap((entry, i) => [
      ...uint(entry.id),
      ...("unit" in entry ? [0, ...uint(entry.unit)] : [1, entry.tech]),
      ...uint(i === 0 ? (b.progress ?? 0) : 0),
      ...uint(500),
    ]),
    0,
    0,
    b.occupied ? 2 : 0,
    0,
    0,
    0,
    0, // Wood upkeep.
    // No bridge span.
    0,
  ];
}
export function playerState(
  age: number,
  researched = 0,
  population = 4,
  cap = 5,
  food = 10000,
) {
  return [
    0,
    ...uint(food),
    ...uint(10000),
    ...uint(10000),
    ...uint(10000),
    population,
    cap,
    age,
    ...uint(researched),
    ...playerEconomyTail,
  ];
}

/** Wire fixture: real WASM picking, command dispatch and DOM. Simulation tests
 * separately exercise authoritative acceptance, costs and completion. */
export async function productionFixture(
  page: Page,
  buildings: ProductionBuilding[],
  age = 0,
  researched = 0,
  verdicts: {
    trainResults?: number[];
    nativeMenu?: boolean;
  } = {},
) {
  if (verdicts.nativeMenu) {
    await gameAssets(page, true);
    await nativeMenuArt(page);
  }
  let revision: number[] = [1],
    socket: WebSocketRoute | undefined,
    tick = 0;
  const player = playerState(age, researched);
  const encoded = buildings.map(productionBuilding);
  const update = (nextPlayer = player) => {
    if (nextPlayer !== player) player.splice(0, player.length, ...nextPlayer);
    socket?.send(
      Buffer.from([
        2,
        ...revision,
        ...uint(++tick),
        0,
        0,
        1,
        ...player,
        buildings.length,
        ...buildings.flatMap(productionBuilding),
        0,
      ]),
    );
  };
  const commands = await inputFixture(
    page,
    "webgpu",
    encoded,
    false,
    0,
    (bytes, route) => {
      socket = route;
      if (bytes[0] === 1) {
        buildings.forEach((building, i) => {
          encoded[i] = productionBuilding(building);
        });
        revision = [];
        for (const byte of bytes.subarray(1)) {
          revision.push(byte);
          if (byte < 128) break;
        }
      }
      if (bytes[0] === 64 || bytes[0] === 65)
        route.send(Buffer.from([3, bytes[1] ?? 0, 0, ...uint(tick)]));
      if (bytes[0] === 5 || bytes[0] === 43) {
        const batch = bytes[0] === 43;
        // The unit code is a postcard u16. Its width also moves the batch
        // length and building IDs by a byte for high-numbered units.
        let at = batch ? 2 : 3;
        let kind = 0;
        for (let shift = 0; shift <= 14; shift += 7) {
          const byte = bytes[at++] ?? 0;
          kind += (byte & 127) << shift;
          if (byte < 128) break;
        }
        const ids = batch ? bytes.subarray(at + 1) : bytes.subarray(2, 3);
        let result: number | undefined;
        for (const id of ids) {
          const building = buildings.find((b) => b.id === id);
          if (!building) continue;
          const verdict = verdicts.trainResults?.shift() ?? 0;
          if (result === undefined || verdict === 0) result = verdict;
          if (verdict === 0) {
            building.queue ??= [];
            building.queue.push(kind);
          }
        }
        if (result !== undefined) {
          route.send(Buffer.from([3, bytes[1] ?? 0, result, ...uint(tick)]));
          update();
        }
      }
    },
    { player, originalArt: verdicts.nativeMenu },
  );
  const send = (bytes: number[]) => socket?.send(Buffer.from(bytes));
  return { commands, update, send };
}
