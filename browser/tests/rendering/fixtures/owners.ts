import { gameplayVersion } from "../../wire/handshake.js";
import type { Page } from "@playwright/test";
import {
  militiaCombat,
  scoutCombat,
  villagerCombat,
} from "../../wire/combat.js";
import {
  darkAgeState,
  playerEconomyTail,
  townCenterState,
} from "../../wire/buildings.js";
import { disabledFog } from "../../wire/fog.js";

const positions = [
  [8192.5, 8192.5],
  [8195.5, 8192.5],
  [8189.5, 8192.5],
  [8192.5, 8189.5],
  [8192.5, 8195.5],
  [8187.5, 8192.5],
  [8192.5, 8187.5],
  [8197.5, 8192.5],
  [8192.5, 8197.5],
  [8198.5, 8189.5],
];
function uint(input: number): number[] {
  let value = Math.round(input);
  const bytes: number[] = [];
  do {
    const digit = value % 128;
    value = Math.floor(value / 128);
    bytes.push(digit + (value ? 128 : 0));
  } while (value);
  return bytes;
}

// `awayFromPlace` piles the villagers (ids 3 and up) that many tiles east of
// the spawn, clear of the town centre, and gives them the scout's owner, so
// far view shows one counted army, made of militia: villagers are not armies.
export async function ownersFixture(page: Page, awayFromPlace = 0) {
  const orders: number[] = [];
  await page.routeWebSocket("**/game/ws", (socket) => {
    socket.onMessage((message) => {
      const bytes =
        typeof message === "string" ? Buffer.from(message) : message;
      if (bytes[0] === 0)
        socket.send(
          Buffer.from([
            0,
            gameplayVersion,
            1,
            0,
            0,
            ...uint(32768),
            ...uint(32768),
            ...uint(1024),
            20,
            0,
            ...Array<number>(24).fill(1),
          ]),
        );
      if (bytes[0] !== 0 && bytes[0] !== 1) orders.push(bytes[0] ?? -1);
      if (bytes[0] !== 1) return;
      const revision: number[] = [];
      for (const byte of bytes.subarray(1)) {
        revision.push(byte);
        if (byte < 128) break;
      }
      const units = positions.flatMap(([x = 0, y = 0], id) => [
        id,
        awayFromPlace && id >= 3 ? 0 : id === 9 ? 99 : id,
        ...uint(
          (awayFromPlace && id >= 3
            ? 8192.5 + awayFromPlace + (id - 3) * 0.2
            : x) * 2048,
        ),
        ...uint((awayFromPlace && id >= 3 ? 8192.5 : y) * 2048),
        0,
        0,
        0,
        id === 0 ? 1 : awayFromPlace && id >= 3 ? 2 : 0,
        0,
        0,
        0,
        ...(id === 0
          ? scoutCombat
          : awayFromPlace && id >= 3
            ? militiaCombat
            : villagerCombat),
      ]);
      socket.send(
        Buffer.from([
          1,
          ...revision,
          0,
          positions.length,
          ...units,
          1,
          0,
          ...uint(200),
          ...uint(200),
          100,
          ...uint(200),
          3,
          5,
          ...darkAgeState,
          ...playerEconomyTail,
          1,
          40,
          3,
          0,
          ...uint(8186 * 2),
          ...uint(8186 * 2),
          ...uint(8190 * 2),
          ...uint(8190 * 2),
          ...townCenterState,
        ]),
      );
      socket.send(disabledFog(revision));
      const seats = [
        [1, "Ashford"],
        [3, "Briarford"],
      ] as const;
      socket.send(
        Buffer.from([
          15,
          ...revision,
          0,
          seats.length,
          ...seats.flatMap(([id, name]) => [
            id,
            1,
            name.length,
            ...Buffer.from(name),
            0,
            0,
            0, // No truce.
          ]),
          0,
          0,
          0,
          0,
          0,
          0,
          0, // Allied flares.
          0, // Match chat.
          0, // Allied Victory.
          0, // Open deals.
          0, // No listed towns.
          0, // No crown.
        ]),
      );
    });
  });
  return orders;
}
