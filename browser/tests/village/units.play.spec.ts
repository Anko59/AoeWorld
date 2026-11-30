import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { centerVillage, freshHud } from "./fixtures/resources.js";

type Actor = {
  id: number;
  kind: string;
  x: number;
  y: number;
  hp: number;
  task: string;
};
const actors = async (page: Page): Promise<Actor[]> =>
  JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  ) as Actor[];

async function click(
  page: Page,
  kind: string,
  button: "left" | "right" = "left",
) {
  await freshHud(page);
  const actor = (await actors(page)).find((a) => a.kind === kind && a.hp > 0);
  if (!actor) throw new Error(`${kind} missing from the authoritative HUD`);
  await page.mouse.click(actor.x, actor.y, { button });
  return actor;
}
