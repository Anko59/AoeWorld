import { expect, type Page } from "@playwright/test";
import { writeFile } from "node:fs/promises";

type Actor = { id: number; kind: string; x: number; y: number; owned: boolean };

/** Local before/after footage: real training, micro and queued client orders. */
export async function captainsControlProof(
  page: Page,
  url: string,
  side: "before" | "after",
) {
  expect(
    (
      await page.request.post(`${url}maps/reset?scenario=captain-army`)
    ).status(),
  ).toBe(204);
  await page.goto(`${url}?play=1#x=106&y=128&zoom=0.5&renderer=webgl2`);
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-village-art",
    "native",
  );
  const actors = async (): Promise<Actor[]> =>
    JSON.parse(
      (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
    );
  const select = async (kind: string, group = false) => {
    // A newly trained unit's native sprite can arrive after its HUD record.
    // Click its body using a fresh rendered position, then wait for selection.
    await expect
      .poll(async () => {
        const actor = (await actors()).find((a) => a.kind === kind && a.owned);
        if (!actor) return "";
        const y = actor.y - (kind === "Castle" ? 0 : 8);
        if (group) await page.mouse.dblclick(actor.x, y);
        else await page.mouse.click(actor.x, y);
        return page.locator("#selection").getAttribute("data-kind");
      })
      .toBe(kind);
  };
  const caption = async (text: string) => {
    await page.evaluate(
      ({ side, text }) => {
        let label = document.getElementById("captains-proof-caption");
        if (!label) {
          label = document.createElement("div");
          label.id = "captains-proof-caption";
          label.style.cssText =
            "position:fixed;top:8px;left:240px;z-index:99999;background:#101820ee;color:white;padding:12px;pointer-events:none;font:18px sans-serif";
          document.body.append(label);
        }
        label.textContent = `${side.toUpperCase()}: ${text}`;
      },
      { side, text },
    );
  };
  const roster = async () => {
    const status = (await page.locator("#steward-status").textContent()) ?? "";
    return Number(/(\d+) soldiers/.exec(status)?.[1] ?? NaN);
  };
  await caption("Train a Captain and give one soldier a direct order");
  await select("Castle");
  await page.locator("#train-captain").click();
  await expect
    .poll(async () => (await actors()).some((a) => a.kind === "Captain"), {
      timeout: 25_000,
    })
    .toBe(true);
  await select("Captain");
  const original = await roster();
  expect(original).toBeGreaterThan(0);
  await select("Militia");
  await page.locator("#stop-units").click();
  await select("Captain");
  await expect.poll(roster).toBe(original);
  await caption("The soldier keeps his company place");
  await page.waitForTimeout(16_000);
  await page.locator("#captain-hold").click();
  await page.waitForTimeout(1500);
  const afterOrder = await roster();
  await caption(
    `Captain Stop: ${afterOrder} soldiers (started with ${original})`,
  );
  await page.screenshot({
    path: `../.cache/showcase/captains-${side}-micro.png`,
  });
  await page.waitForTimeout(2500);

  await caption("Captain: move, then Shift-right-click another destination");
  await page.mouse.click(1000, 280, { button: "right" });
  await page.keyboard.down("Shift");
  await page.mouse.click(450, 280, { button: "right" });
  await page.keyboard.up("Shift");
  await page.waitForTimeout(500);
  const captainMarkers = await page.locator("#waypoint-markers g").count();
  await page.screenshot({
    path: `../.cache/showcase/captains-${side}-queue.png`,
  });
  await page.waitForTimeout(2500);
  await page.locator("#captain-hold").click();

  await select("Militia", true);
  const button = side === "before" ? "left" : "right";
  await caption(
    `Attack-move: first destination, then two Shift-${button}-clicks`,
  );
  await page.locator("#attack-move-units").click();
  await page.mouse.click(1050, 340, { button });
  await page.locator("#attack-move-units").click();
  await page.keyboard.down("Shift");
  await page.mouse.click(450, 300, { button });
  await page.mouse.click(950, 400, { button });
  await page.keyboard.up("Shift");
  await page.waitForTimeout(500);
  const attackMarkers = await page.locator("#waypoint-markers g").count();
  const mode = await page.locator("#scene").getAttribute("data-order-mode");
  await page.screenshot({
    path: `../.cache/showcase/captains-${side}-attack-queue.png`,
  });
  await page.waitForTimeout(4000);
  await writeFile(
    `../.cache/showcase/captains-${side}.json`,
    JSON.stringify(
      { original, afterOrder, captainMarkers, attackMarkers, mode },
      null,
      2,
    ),
  );
  const video = page.video();
  await page.close();
  await video?.saveAs(`../.cache/showcase/captains-${side}.webm`);
  if (side === "after") {
    expect(afterOrder).toBe(original);
    expect(captainMarkers).toBe(2);
    expect(attackMarkers).toBeGreaterThanOrEqual(3);
    expect(mode).toBe("");
  }
}
