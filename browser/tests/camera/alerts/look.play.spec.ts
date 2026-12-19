import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { type Still } from "../still-map.js";
import { alertMap } from "./alert-page.js";

test("a star is drawn over the marks, the frame and an order's ping, and under the view marker", async ({
  page,
}) => {
  await alertMap(page, "native");
  const seen = await page.evaluate(() => {
    const still = Reflect.get(window, "still") as Still;
    const navigation = Reflect.get(window, "aoeNavigation") as {
      hits(places: Float64Array): void;
      bindOrders(send: () => number): void;
    };
    const { map } = still;
    const [x, y] = [
      map.left + map.width / 2 + 46,
      map.top + map.height / 2 + 20,
    ] as const;
    // The star stands 12 px beside the camera: 70 tiles off its screen.
    const camera = still.at(40, 20);
    still.overview(
      still.block([46, 20], [30, 20], {
        kind: 8,
        owner: 1,
        colour: 0x0000ff,
      }),
    );
    still.present(...camera);
    navigation.bindOrders(() => 2);
    document.getElementById("minimap-map")?.dispatchEvent(
      new PointerEvent("pointerdown", {
        bubbles: true,
        cancelable: true,
        button: 2,
        clientX: x,
        clientY: y,
      }),
    );
    navigation.hits(Float64Array.from(still.at(52, 20)));
    still.present(...camera);

    // The order of hits is the order of painting, once all of it takes them.
    const style = document.createElement("style");
    style.textContent =
      "#minimap-marker, #minimap-marker *, #minimap-marks *, [data-minimap-alert], [data-minimap-alert] * { pointer-events: all !important; }";
    document.head.append(style);
    const layers =
      "#minimap-marker,[data-minimap-ping],[data-minimap-alert],#minimap-marks";
    const stack = document.elementsFromPoint(x, y).flatMap((node) => {
      const layer = node.closest(layers);
      if (!layer || layer.matches("[data-minimap-ping]")) return [];
      return [layer.matches("[data-minimap-alert]") ? "star" : layer.id];
    });
    const ping = document.querySelector("[data-minimap-ping]");
    const star = document.querySelector("[data-minimap-alert]");
    const border = document.getElementById("minimap-border");
    const mark = [...document.querySelectorAll("#minimap-marks path")]
      .filter((node) => node.closest(layers)?.id === "minimap-marks")
      .at(-1);
    if (!ping || !star || !mark || !border)
      throw new Error("A layer is missing");
    const { DOCUMENT_POSITION_FOLLOWING: after } = Node;
    const follows = (first: Element, then: Element) =>
      (first.compareDocumentPosition(then) & after) !== 0;
    return {
      stack: [...new Set(stack)],
      order: [
        follows(mark, border),
        follows(border, ping),
        follows(ping, star),
      ],
    };
  });
  expect(seen.stack).toEqual(["minimap-marker", "star", "minimap-marks"]);
  expect(seen.order, "marks, frame, ping, star").toEqual([true, true, true]);
});
