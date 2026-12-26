import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("a layer that is switched off gives its pictures back, and shows the same when it is on again", async ({
  page,
}) => {
  await page.route("**/letting-go-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/letting-go-test");
  const seen = await page.evaluate(async () => {
    const made: HTMLCanvasElement[] = [];
    const create = document.createElement.bind(document);
    document.createElement = ((tag: string) => {
      const node = create(tag);
      if (node instanceof HTMLCanvasElement) made.push(node);
      return node;
    }) as typeof document.createElement;
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: create("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    // The camera moves a little and back: each place is a redraw, and what is
    // kept is painted from the second redraw of a zoom on. A new score draws
    // the last place twice, so what lies under the men is kept in every sample.
    let score = 0;
    const frames = async () => {
      for (const x of [501, 502, 501, 500, 500]) {
        window.dispatchEvent(
          new CustomEvent("aoe-scores", {
            detail: [0, 0, 1, 0, ++score, 0, 0, 0],
          }),
        );
        strategic.frame([1024, 1024, x, 500, 1280, 720, 0.05, 1, 1]);
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
    };
    const far = document.getElementById("strategic-scene") as HTMLCanvasElement;
    const megapixels = () =>
      made.reduce((sum, c) => sum + c.width * c.height, 0) / 1e6;
    const colour = (x: number, y: number) =>
      Array.from(far.getContext("2d")?.getImageData(x, y, 1, 1).data ?? []);
    const toggle = (layer: string) =>
      document
        .querySelector<HTMLButtonElement>(
          `#strategic-layers [data-layer="${layer}"]`,
        )
        ?.click();
    const read = async (layer: string) => {
      const sample = () => ({ size: megapixels(), at: colour(640, 360) });
      await frames();
      const on = sample();
      toggle(layer);
      await frames();
      const off = sample();
      toggle(layer);
      await frames();
      const again = sample();
      return {
        freed: on.size - off.size,
        hidden: String(on.at) !== String(off.at),
        same: String(on.at) === String(again.at),
      };
    };
    strategic.update([], [], [490, 490, 510, 510, 23], []);
    const roads = await read("roads");
    strategic.update([], [], [], []);
    const land: number[] = [];
    for (let y = 400; y < 600; y++) land.push(400, y, 600, 0x2_ff0000);
    strategic.holdings(land, 1);
    return { roads, ownership: await read("ownership") };
  });
  // The roads lie on one picture wider than the screen, the realms on squares.
  for (const layer of [seen.roads, seen.ownership]) {
    expect(layer.freed).toBeGreaterThan(1.5);
    expect(layer.hidden).toBe(true);
    expect(layer.same).toBe(true);
  }
});

test("a hidden page works off the changes of resources instead of keeping them", async ({
  page,
}) => {
  await page.route("**/letting-go-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/letting-go-test");
  const sizes = await page.evaluate(async () => {
    // What a browser does to a page nobody sees.
    Object.defineProperty(document, "hidden", { value: true });
    window.requestAnimationFrame = () => 1;
    const module = "/navigation/landscape/resources.js";
    const { initResources } = await import(module);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(1024, 1024);
    const nodes: number[] = [];
    // More than one step takes: kind, x, y and the id as two halves.
    for (let n = 0; n < 6000; n++) {
      const x = n % 1000;
      const y = Math.floor(n / 1000);
      nodes.push(1, x + 0.5, y + 0.5, (x << 1) | (y << 19), 0);
    }
    const sizes = [];
    resources.add(nodes);
    sizes.push(resources.size);
    resources.remove([0, 0], false, false);
    sizes.push(resources.size);
    return sizes;
  });
  expect(sizes[0]).toBeLessThan(6000);
  expect(sizes[1]).toBe(5999);
});

test("repeated HUD lists cost one pass while drawing falls behind", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const module = "/navigation/landscape/resources.js";
    const { initResources } = await import(module);
    // Hold the frame clock, then allow one 1,024-node step per frame.
    const frames: FrameRequestCallback[] = [];
    window.requestAnimationFrame = (run) => frames.push(run);
    let time = 0;
    performance.now = () => (time += 10);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(1024, 1024);
    const nodes = new Float64Array(12_000 * 5);
    for (let n = 0; n < nodes.length / 5; n++) {
      const x = n % 1000;
      const y = Math.floor(n / 1000);
      nodes.set([1, x + 0.5, y + 0.5, (x << 1) | (y << 19), 0], n * 5);
    }
    for (let n = 0; n < 20; n++) resources.add(nodes);
    // Deplete a tree still in the queue, then discover a placed mine on
    // that same tile. Neither may be lost when WASM reuses its memory.
    const mine = new Float64Array([2, 0.5, 10.5, 10 << 19, 32]);
    resources.remove([10 << 19, 0], false, false);
    resources.add(mine);
    nodes.fill(0);
    mine.fill(0);
    for (let n = 0; n < 10; n++) frames.shift()?.(time);
    const total = (kind: number) =>
      (resources.items(1) as { side: number; count: number }[]).reduce(
        (sum, cell) => sum + (cell.side === kind ? cell.count : 0),
        0,
      );
    return { waiting: frames.length, trees: total(1), gold: total(2) };
  });
  expect(result).toEqual({ waiting: 0, trees: 11_999, gold: 1 });
});
