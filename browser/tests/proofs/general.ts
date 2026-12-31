import { expect, type Page } from "@playwright/test";

type Actor = { kind: string; x: number; y: number; owned: boolean };

/** A real selection, a quote before committing and the three campaign orders. */
export async function generalProof(page: Page, url: string) {
  const reset = await page.request.post(
    `${url}maps/reset?scenario=general-armies`,
  );
  expect(reset.status()).toBe(204);
  await page.goto(`${url}?play=1#x=107&y=129&zoom=0.56&renderer=webgl2`);
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  const scene = page.locator("#scene");
  const select = async (kind: string) => {
    await expect
      .poll(async () => {
        const actors: Actor[] = JSON.parse(
          (await scene.getAttribute("data-actors")) ?? "[]",
        );
        const unit = actors.find((a) => a.owned && a.kind === kind);
        if (!unit) return null;
        await page.mouse.click(unit.x, unit.y - (kind === "Castle" ? 0 : 9));
        return page.locator("#selection").getAttribute("data-kind");
      })
      .toBe(kind);
  };
  await select("Castle");
  await expect(page.locator("#train-general")).toBeEnabled();
  await select("General");
  const rows = page.locator("#general-list li[data-captain]");
  const order = page.locator("#general-order");
  await expect(rows).toHaveCount(3);
  await expect(rows.first()).toBeVisible();
  await page.locator("#general-trainer").click();
  const count = page.locator("#general-count");
  await count.press("ArrowRight");
  await expect(page.locator("#general-price")).toHaveText(
    "1 new · 800 food · 800 gold",
  );
  await expect(order).toContainText("Idle");
  await count.press("ArrowLeft");
  const place = async (button: string) => {
    await page.locator(button).click();
    await expect(scene).toHaveAttribute("data-order-mode", "role");
    const box = await scene.boundingBox();
    if (!box) throw new Error("Missing map");
    await scene.click({ position: { x: box.width * 0.7, y: box.height / 2 } });
  };
  await place("#general-gather");
  await expect(order).toContainText("Gather at");
  await page.locator("#general-armies").click();
  await place("#general-move");
  await expect(order).toContainText("Move to");
  await page.locator("#general-defeat").click();
  await expect(order).toContainText("Defeat");
  await expect(rows.filter({ hasText: "Marching" })).toHaveCount(3);
  await page.locator("#general-hold").click();
  await expect(order).toContainText("Idle");
  await select("Captain");
  await expect(page.locator("#general-sheet")).toBeHidden();
}
