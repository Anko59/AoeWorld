// A far view over a made-up kingdom, for the specs that read its symbols.
import type { Page } from "@playwright/test";

export const MINE = 0x4191f5;
export const THEIRS = 0xe0302a;
export const CENTRE = 4000;
export type Symbol = {
  layer: string;
  lane: number;
  x: number;
  y: number;
  half: number;
  above: number;
  below: number;
  count: number;
};
export type Board = {
  settlements(rows: number[]): void;
  resources(rows: number[]): void;
  forces(rows: number[]): void;
  provinceMap(hash: string): void;
  depleted(ids: number[], begin: boolean, complete: boolean): void;
  seats(rows: number[]): void;
  receive(...rows: number[][]): void;
  reset(): void;
  frame(state: number[]): boolean;
  entity(x: number, y: number): number;
  pick(x: number, y: number): number[] | null;
};
type Frame = { zoom: number; x?: number; y?: number };

export const men = (
  x: number,
  y: number,
  count: number,
  owner = 1,
  tag = 32,
): number[] =>
  Array.from({ length: count }, () => [
    tag + (owner === 1 ? 8 : 0),
    x,
    y,
    owner,
    owner === 1 ? MINE : THEIRS,
  ]).flat();
export const VILLAGER = 34;

// A Steward's Town Center (id, tile) as the client reports it.
export const steward = (id: number, x: number, y: number) => [
  id,
  x,
  y,
  0,
  id + 5000,
  25,
  27,
  0,
];
export const army = (id: number, x: number, y: number) => [
  id,
  x,
  y,
  1,
  0,
  42,
  0,
  0,
  NaN,
  NaN,
  20,
  10,
  6,
  4,
  2,
  4,
  MINE,
];

export async function board(
  page: Page,
  world: {
    units?: number[];
    sites?: number[];
    nodes?: number[];
    seats?: number[];
    castles?: number[];
    workers?: number[];
    armies?: number[];
  },
  menu = "",
) {
  await page.route("**/groups-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>${menu}`,
    }),
  );
  await page.goto("/groups-test");
  await page.evaluate(async (world) => {
    const { initStrategic } = (await import(
      "/navigation/strategic.js" as string
    )) as { initStrategic(fog: object, actors: object): Board };
    const units = world.units ?? [];
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => units, revision: () => 1 },
    );
    strategic.settlements(world.sites ?? []);
    strategic.resources(world.nodes ?? []);
    strategic.seats(world.seats ?? []);
    strategic.receive(
      world.armies ?? [],
      world.castles ?? [],
      [],
      [],
      world.workers ?? [],
      [],
    );
    (window as unknown as { board: Board }).board = strategic;
  }, world);
  return ({ zoom, x = 4000, y = 4000 }: Frame) =>
    page.evaluate(
      ([zoom, x, y]) => {
        const { board } = window as unknown as { board: Board };
        board.frame([8000, 8000, x, y, 1280, 720, zoom, zoom < 1 / 32 ? 2 : 1]);
        const canvas =
          document.querySelector<HTMLCanvasElement>("#strategic-scene");
        return JSON.parse(canvas?.dataset.symbols ?? "[]") as Symbol[];
      },
      [zoom, x, y] as const,
    );
}

export const of = (symbols: Symbol[], layer: string) =>
  symbols.filter((s) => s.layer === layer);
export const sum = (symbols: Symbol[]) =>
  symbols.reduce((n, s) => n + s.count, 0);
export const overlaps = (symbols: Symbol[]) =>
  symbols.flatMap((a, i) =>
    symbols
      .slice(i + 1)
      .filter(
        (b) =>
          Math.abs(a.x - b.x) < a.half + b.half - 0.01 &&
          a.y - a.above < b.y + b.below - 0.01 &&
          b.y - b.above < a.y + a.below - 0.01,
      )
      .map((b) => [a, b]),
  );
