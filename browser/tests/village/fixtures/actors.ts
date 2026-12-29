import type { Page } from "@playwright/test";

export type Actor = {
  id: number;
  player: number;
  owned: boolean;
  selected: boolean;
  kind: string;
  x: number;
  y: number;
  hp: number;
  maxHp: number;
  task: string;
};

export async function actors(page: Page): Promise<Actor[]> {
  return JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  );
}

export async function select(page: Page, kind: string) {
  const actor = (await actors(page)).find((a) => a.kind === kind);
  if (!actor) throw new Error(`${kind} missing`);
  await page.mouse.click(actor.x, actor.y);
}
