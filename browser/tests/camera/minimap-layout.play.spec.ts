import { expect } from "@playwright/test";
import { test } from "../../server.js";

/** The records the minimap is drawn from. */
type Shown = { records: ArrayLike<number>; stride: number };

test("actor updates retain minimap marks without synchronous layout reads", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const { initMinimapView } = await import("/navigation/view.js" as string);
    const panel = document.createElement("div");
    panel.innerHTML =
      '<svg width="256" height="256"><g id="minimap-view"></g><g id="minimap-marks"></g></svg><button id="minimap-zoom"></button>';
    document.body.append(panel);
    const svg = panel.querySelector("svg");
    if (!svg) throw new Error("Minimap SVG missing");
    const view = initMinimapView(svg, panel, () => {});
    view.update([512, 512], [256, 256]);
    svg.dispatchEvent(new WheelEvent("wheel", { deltaY: -950 }));
    await new Promise<void>((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
    );
    let reads = 0;
    const bounds = svg.getBoundingClientRect.bind(svg);
    svg.getBoundingClientRect = () => {
      reads++;
      return bounds();
    };
    view.actors([0, 256, 256, 1, 0xff0000]);
    const first = panel.querySelector("#minimap-marks path");
    if (!first) throw new Error("Initial actor mark missing");
    const before = first.outerHTML;
    view.actors([0, 320, 256, 1, 0xff0000]);
    const second = panel.querySelector("#minimap-marks path");
    if (!second) throw new Error("Moved actor mark missing");
    const moved = second.outerHTML;
    view.actors([0, 320, 256, 1, 0xff0000]);
    const retained = panel.querySelector("#minimap-marks path") === second;
    view.actors([]);
    return {
      reads,
      before,
      moved,
      retained,
      remaining: panel.querySelectorAll("path").length,
    };
  });
  expect(result.moved).not.toBe(result.before);
  expect(result.retained).toBe(true);
  expect(result.remaining).toBe(0);
  expect(result.reads).toBe(0);
});

test("dense typed actor streams are copied without per-value iterator work and survive source reuse", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const { initMinimapView } = await import("/navigation/view.js" as string);
    const panel = document.createElement("div");
    panel.innerHTML =
      '<svg width="256" height="256"><g id="minimap-view"></g><g id="minimap-marks"></g></svg><button id="minimap-zoom"></button>';
    document.body.append(panel);
    const svg = panel.querySelector("svg");
    if (!svg) throw new Error("Minimap SVG missing");
    const view = initMinimapView(svg, panel, () => {});
    view.update([512, 512], [256, 256]);
    svg.dispatchEvent(new WheelEvent("wheel", { deltaY: -950 }));
    const values = new Float64Array(20_000 * 5);
    for (let at = 0; at < values.length; at += 5)
      values.set([0, 256, 256, 1, 0xff0000], at);
    let iterations = 0;
    const original = values[Symbol.iterator].bind(values);
    Object.defineProperty(values, Symbol.iterator, {
      value: function* () {
        for (const value of original()) {
          iterations++;
          yield value;
        }
      },
    });
    view.actors(values);
    const copied = view.records();
    values.fill(-1); // Rust can overwrite/grow its memory as soon as the bridge returns.
    return {
      iterations,
      length: copied.length,
      first: Array.from(copied.slice(0, 5)),
      last: Array.from(copied.slice(-5)),
      given: view.shown().records.length,
      drawn: panel.querySelectorAll("#minimap-marks path").length,
    };
  });
  expect(result.length).toBe(100_000);
  expect(result.first).toEqual([0, 256, 256, 1, 0xff0000]);
  expect(result.last).toEqual(result.first);
  expect(result.given).toBe(100_000);
  expect(result.drawn).toBe(1);
  expect(result.iterations).toBe(0);
});

test("the native minimap fills its art opening and every control fits its socket at each menu scale", async ({
  page,
}) => {
  await page.goto("/?play=1");
  const frame = page.locator("#bottom-panel");
  await frame.evaluate((node) => {
    (node as HTMLElement).dataset.frame = "native";
    const map = node.querySelector<HTMLElement>("#minimap");
    if (!map) throw new Error("Missing minimap panel");
    map.style.setProperty("--frame-width", "413.5px");
    map.style.setProperty("--frame-height", "202px");
  });

  for (const [width, height, scale] of [
    [1920, 1080, 1],
    [1280, 720, 1],
    [1100, 720, 0.8],
    [900, 600, 0.65],
    [768, 600, 0.5],
  ] as const) {
    await page.setViewportSize({ width, height });
    const geometry = await frame.evaluate((node) => {
      const area = (selector: string) => {
        const element = node.querySelector(selector);
        if (!element) throw new Error(`Missing ${selector}`);
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x, y, width, height };
      };
      return {
        panel: area("#minimap"),
        map: area("#minimap-map"),
        sockets: ["jumps", "view", "layers", "display"].map((kind) =>
          area(`.map-${kind}`),
        ),
        controls: Array.from(node.querySelectorAll("#map-navigation button"))
          .filter((button) => button.getClientRects().length > 0)
          .map((button) => {
            const { x, y, width, height } = button.getBoundingClientRect();
            const top = document.elementFromPoint(
              x + width / 2,
              y + height / 2,
            );
            return button.contains(top);
          }),
      };
    });
    const near = (actual: number, expected: number) =>
      expect(Math.abs(actual - scale * expected)).toBeLessThan(0.06);
    const { panel, map, sockets } = geometry;
    near(map.x - panel.x, 50.5);
    near(map.y - panel.y, 12);
    near(map.width, 346);
    near(map.height, 188);
    for (const [i, center] of [
      [75.75, 59.25],
      [371, 59.25],
      [75.75, 153.25],
      [371, 153.25],
    ].entries()) {
      const socket = sockets[i];
      if (!socket || center[0] === undefined || center[1] === undefined)
        throw new Error("Missing socket geometry");
      near(socket.x - panel.x + socket.width / 2, center[0]);
      near(socket.y - panel.y + socket.height / 2, center[1]);
      near(socket.width, 36);
      near(socket.height, 36);
    }
    expect(geometry.controls).toEqual(Array<boolean>(8).fill(true));
  }
});

test("a minimap zoomed in asks for buildings and keeps its cells until they come", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const seen = await page.evaluate(async () => {
    const { initMinimapView } = await import("/navigation/view.js" as string);
    const panel = document.createElement("div");
    panel.innerHTML =
      '<svg width="256" height="256"><g id="minimap-view"></g><g id="minimap-marks"></g></svg><button id="minimap-zoom"></button>';
    document.body.append(panel);
    const svg = panel.querySelector("svg");
    if (!svg) throw new Error("Minimap SVG missing");
    const view = initMinimapView(svg, panel, () => {});
    const marks = () => {
      const { records, stride } = view.shown() as Shown;
      const counted: string[] = [];
      for (let at = 0; at < records.length; at += stride) {
        const count = stride === 6 ? records[at + 5] : 1;
        counted.push((records[at] ?? 0) & 1 ? `0 ${count}` : `${count} 0`);
      }
      return counted;
    };
    view.update([512, 512], [256, 256]);
    view.minimap([1, 256, 256, 1, 0xff0000, 3]);
    const wide = view.wantsBuildings();
    view.actors([0, 256, 256, 1, 0xff0000]);
    const cells = marks();
    svg.dispatchEvent(new WheelEvent("wheel", { deltaY: -950 }));
    const waiting = marks();
    const near = view.wantsBuildings();
    view.actors([1, 256, 256, 1, 0xff0000]);
    return { wide, near, cells, waiting, arrived: marks() };
  });
  expect(seen.wide).toBe(false);
  expect(seen.near).toBe(true);
  expect(seen.cells).toEqual(["0 3"]);
  expect(seen.waiting).toEqual(seen.cells);
  expect(seen.arrived).toEqual(["0 1"]);
});

test("the minimap keeps a few marks for each player, however many units there are", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const nodes = await page.evaluate(async () => {
    const { initMinimapView } = await import("/navigation/view.js" as string);
    const panel = document.createElement("div");
    panel.innerHTML =
      '<svg width="256" height="256"><g id="minimap-view"></g><g id="minimap-marks"></g></svg><button id="minimap-zoom"></button>';
    document.body.append(panel);
    const svg = panel.querySelector("svg");
    if (!svg) throw new Error("Minimap SVG missing");
    const view = initMinimapView(svg, panel, () => {});
    view.update([512, 512], [256, 256]);
    const count = (units: number) => {
      // Three players, spread over the whole map: nearly every place is taken.
      const values = new Float64Array(units * 6);
      for (let unit = 0; unit < units; unit++)
        values.set(
          [0, (unit * 37) % 512, (unit * 101) % 509, unit % 3, unit % 3, 1],
          unit * 6,
        );
      view.minimap(values);
      return panel.querySelectorAll("svg *").length;
    };
    const nodes = { few: count(30), many: count(30_000) };
    // Only the count matters: painting marks over the whole map takes a browser
    // without a graphics card so long that the next test's page never opens.
    panel.remove();
    return nodes;
  });
  expect(nodes.few).toBeGreaterThan(3);
  expect(nodes.many).toBeLessThan(30);
});
