import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test("private effects unlock on click and follow the selected actor", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  const id = "a".repeat(64);
  const sounds = { "select-TownCenter": [id], order: ["b".repeat(64)] };
  const food = {
    page: "fixture-color.png",
    x: 0,
    y: 0,
    width: 16,
    height: 16,
    page_width: 2048,
    page_height: 2048,
  };
  await page.route("**/asset-pack/interface.json", (route) =>
    route.fulfill({ json: { sounds, resources: { food } } }),
  );
  const requests: string[] = [];
  await page.route("**/asset-pack/sound-*.wav", (route) => {
    requests.push(route.request().url());
    const wave = Buffer.alloc(1644);
    wave.write("RIFF");
    wave.writeUInt32LE(1636, 4);
    wave.write("WAVEfmt ", 8);
    wave.writeUInt32LE(16, 16);
    wave.writeUInt16LE(1, 20);
    wave.writeUInt16LE(1, 22);
    wave.writeUInt32LE(8000, 24);
    wave.writeUInt32LE(16000, 28);
    wave.writeUInt16LE(2, 32);
    wave.writeUInt16LE(16, 34);
    wave.write("data", 36);
    wave.writeUInt32LE(1600, 40);
    return route.fulfill({ contentType: "audio/wav", body: wave });
  });
  await page.addInitScript(() => {
    const start = AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start = function (...args) {
      document.body.dataset["started"] = String(this.buffer?.duration);
      start.apply(this, args);
    };
  });
  expect(
    (await request.post("/maps/reset?scenario=feudal-economy")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=128&y=128&zoom=.8");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#sound-toggle")).toBeEnabled();
  await expect(page.locator("html")).toHaveAttribute(
    "data-interface-art",
    "icons",
  );
  await freshHud(page);
  expect(requests).toHaveLength(0);
  await page.locator("#menu-toggle").click();
  await page.locator("#sound-toggle").click();
  await expect(page.getByRole("slider", { name: "Replies" })).toBeVisible();
  await page.locator("#resume-game").click();
  await page.keyboard.press("Escape");
  await freshHud(page);
  await page.keyboard.press("h");
  await expect(page.locator("body")).toHaveAttribute("data-started", /^0\.1/);
  expect(requests[0]).toContain(id);
  // Fallback renderers clone the canvas, which drops node listeners.
  await page.locator("#scene").evaluate((original) => {
    const copy = original.cloneNode() as HTMLCanvasElement;
    original.replaceWith(copy);
    try {
      copy.dispatchEvent(
        new PointerEvent("pointerdown", { button: 2, bubbles: true }),
      );
    } finally {
      copy.replaceWith(original);
    }
  });
  await expect.poll(() => requests.length).toBe(2);
});

test("idle buildings are silent and losses never introduce a speaker", async ({
  page,
}) => {
  await gameAssets(page, true);
  await page.goto("/?skipIntro=1&menu=1");
  const actual = await page.evaluate(async (path) => {
    const { nearest, addedMember } = (await import(path)) as {
      nearest(
        actors: object[],
        width: number,
        height: number,
        zoom: number,
      ): { kind: string }[];
      addedMember(before: object[], after: object[]): boolean;
    };
    const town = {
      kind: "TownCenter",
      task: "Attacking",
      hp: 10,
      x: 50,
      y: 80,
    };
    const archer = { ...town, kind: "Archer", x: 70 };
    const army = [{ id: 1 }, { id: 2 }, { id: 3 }];
    return {
      peace: nearest([town], 100, 100, 1),
      battle: nearest([town, archer], 100, 100, 1).map((a) => a.kind),
      far: nearest([archer], 100, 100, 0.1),
      losses: addedMember(army, army.slice(1)),
      reinforcement: addedMember(army, [{ id: 4 }]),
    };
  }, "/interface/sound/events.js");
  expect(actual).toEqual({
    peace: [],
    battle: ["Archer"],
    far: [],
    losses: false,
    reinforcement: true,
  });
});
