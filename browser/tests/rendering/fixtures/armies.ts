import { gameplayVersion } from "../../wire/handshake.js";
import type { Page } from "@playwright/test";
import {
  militiaCombat,
  postcardFields,
  scoutCombat,
} from "../../wire/combat.js";
import { fogState } from "../../wire/fog.js";

function uint(value: number): number[] {
  const bytes: number[] = [];
  do {
    const digit = value % 128;
    value = Math.floor(value / 128);
    bytes.push(digit + (value ? 128 : 0));
  } while (value);
  return bytes;
}

export const WORLD = 4096;
const CELL = WORLD / 256;
type Box = [x0: number, y0: number, x1: number, y1: number];
export type Army = { x: number; y: number; men: number };

/**
 * A server for one scout of yours and foreign armies, each on one cell of the
 * minimap. As in the game, single men come only for the subscribed ground and
 * every army of the map comes as a count per cell. `hold(true)` keeps answers
 * back until `answer()`, like a server busy with a big world.
 */
export async function armiesServer(page: Page, armies: Army[], fogOff = true) {
  let tick = 0;
  let held = false;
  let send: (bytes: Buffer) => void = () => {
    throw new Error("No client yet");
  };
  const waiting: (() => void)[] = [];
  const asked: Box[] = [];
  let revision = 0;
  const unit = (id: number, player: number, x: number, y: number) => [
    ...uint(id),
    player,
    ...uint(x * 2048),
    ...uint(y * 2048),
    ...[0, 0, 0, player ? 2 : 1, 0, 0, 0],
    ...(player ? militiaCombat : scoutCombat),
  ];
  const cellOf = ({ x, y }: Army) =>
    Math.floor(y / CELL) * 256 + Math.floor(x / CELL);
  const report = () => {
    const forces = armies
      .filter(({ men }) => men)
      .sort((a, b) => cellOf(a) - cellOf(b))
      .flatMap((army) => [...uint(cellOf(army)), 1, 2, ...uint(army.men)]);
    const rows = armies.filter(({ men }) => men).length;
    send(Buffer.from([17, 0, 0, ...uint(rows), ...forces]));
  };
  const fog = (disabled: boolean) => {
    fogOff = disabled;
    const region = asked.at(-1) ?? [0, 0, 1, 1];
    const [x0, y0, x1, y1] = region;
    // Ground in sight around you, and the map cells the armies stand on.
    const lit = Array<number>((x1 - x0) * (y1 - y0)).fill(2);
    const cells = armies
      .map((army): [number, number] => [cellOf(army), army.men ? 2 : 1])
      .sort(([a], [b]) => a - b);
    send(
      disabled
        ? fogState(uint, revision, ++tick, region, [], [], true)
        : fogState(uint, revision, ++tick, region, lit, cells),
    );
  };
  const snapshot = () => {
    const [x0, y0, x1, y1] = asked.at(-1) ?? [0, 0, 0, 0];
    const rows = [unit(1, 0, WORLD / 2, WORLD / 2)];
    armies.forEach(({ x, y, men }, a) => {
      if (x < x0 || y < y0 || x >= x1 || y >= y1) return;
      for (let i = 0; i < men; i++)
        rows.push(unit(1000 * (a + 1) + i, 1, x, y));
    });
    send(
      Buffer.from([
        1,
        ...uint(revision),
        ...uint(++tick),
        ...uint(rows.length),
        ...rows.flat(),
        0,
        0,
      ]),
    );
    fog(fogOff);
    report();
  };
  await page.routeWebSocket("**/game/ws", (socket) => {
    send = (bytes) => {
      socket.send(bytes);
    };
    socket.onMessage((message) => {
      if (typeof message === "string") return;
      if (message[0] === 0) {
        send(
          Buffer.from([
            ...[0, gameplayVersion, 1, 0, 0],
            ...uint(WORLD * 2),
            ...uint(WORLD * 2),
            ...uint(1024),
            ...[20, 0],
            ...Array<number>(24).fill(1),
          ]),
        );
        return;
      }
      if (message[0] !== 1) return;
      const [, rev = 0, x0 = 0, y0 = 0, x1 = 0, y1 = 0] = postcardFields(
        message,
        6,
      );
      const answer = () => {
        revision = rev;
        asked.push([x0 / 2, y0 / 2, x1 / 2, y1 / 2]);
        snapshot();
      };
      if (held) waiting.push(answer);
      else answer();
    });
  });
  return {
    hold: (on: boolean) => {
      held = on;
    },
    waiting: () => waiting.length,
    /** Answers what was asked last; an older question is out of date. */
    answer: () => {
      waiting.splice(0).at(-1)?.();
    },
    report,
    snapshot,
    fog,
    asked,
  };
}

type Symbol = { layer: string; lane: number; count: number };

/** Notes how many men the far view shows in every frame from now on. */
export async function watchMen(page: Page) {
  await page.evaluate(() => {
    const seen = new Set<string>();
    Reflect.set(window, "menShown", seen);
    const look = () => {
      const raw =
        document.getElementById("strategic-scene")?.dataset["symbols"] ?? "[]";
      const men = [0, 0, 0, 0];
      for (const s of JSON.parse(raw) as Symbol[])
        if (s.layer === "armies") men[s.lane] = (men[s.lane] ?? 0) + s.count;
      // Yours, those in sight and those only remembered.
      seen.add(JSON.stringify([men[0], (men[1] ?? 0) + (men[2] ?? 0), men[3]]));
      requestAnimationFrame(look);
    };
    look();
  });
  return () =>
    page.evaluate(() => [...(Reflect.get(window, "menShown") as Set<string>)]);
}
