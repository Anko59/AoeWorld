import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { stillMap, type Still } from "../still-map.js";

test("a ping keeps its place while the minimap zooms and follows the camera", async ({
  page,
}) => {
  await stillMap(page, "native");
  const apart = await page.evaluate(async () => {
    const navigation = Reflect.get(window, "aoeNavigation") as {
      bindOrders(send: () => number): void;
    };
    const still = Reflect.get(window, "still") as Still;
    const { minimapProject } = await import("/minimap.js" as string);
    const svg = document.getElementById("minimap-map");
    if (!svg) throw new Error("#minimap-map is missing");
    Reflect.set(window, "setTimeout", () => 0);
    navigation.bindOrders(() => 2);
    still.present(1000, 1000);
    const { left, top, width, height } = still.map;
    const point = still.at(30, 12);
    const pointer = (type: string, button: number, x: number, y: number) =>
      svg.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          cancelable: true,
          button,
          clientX: left + width / 2 + x,
          clientY: top + height / 2 + y,
        }),
      );
    pointer("pointerdown", 2, 30, 12);
    const apart: number[] = [];
    for (const [factor, camera] of [
      [1, 1000],
      [3, 1000],
      [1, 1060],
    ] as const) {
      still.wheel(factor);
      still.present(camera, camera);
      await still.frames(1);
      const box = document
        .querySelector("[data-minimap-ping]")
        ?.getBoundingClientRect();
      const zoom = Number(
        document.getElementById("minimap")?.dataset["minimapZoom"],
      );
      const place: number[] = minimapProject(point, [2000, 2000], {
        zoom,
        center: zoom === 1 ? [1000, 1000] : [camera, camera],
      });
      apart.push(
        Math.hypot(
          (box?.x ?? NaN) +
            (box?.width ?? NaN) / 2 -
            left -
            ((place[0] ?? NaN) * width) / 256,
          (box?.y ?? NaN) +
            (box?.height ?? NaN) / 2 -
            top -
            ((place[1] ?? NaN) * height) / 256,
        ),
      );
    }
    return apart;
  });
  expect(apart).toHaveLength(3);
  for (const distance of apart) expect(distance).toBeLessThan(2);
});
