import { expect, type Page } from "@playwright/test";

export type Actor = {
  id: number;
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

export async function selectBuilders(page: Page) {
  const workers = (await actors(page)).filter(
    (a) => a.owned && a.kind === "Villager",
  );
  const first = workers[0];
  if (!first) throw new Error("Starting villager missing");
  await page.mouse.dblclick(first.x, first.y);
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-count",
    String(workers.length),
  );
}
