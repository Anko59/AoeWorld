import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../../village/fixtures/resources.js";
import { bluePixels, retainedBluePixels } from "../play-pixels.js";

test("WebGL2 bounds unfinished frames before uploading and resumes on completion", async ({
  page,
}) => {
  test.setTimeout(150_000);
  await gameAssets(page, true);
  await page.addInitScript(() => {
    const original = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (
      this: HTMLCanvasElement,
      kind: string,
      ...args: unknown[]
    ) {
      const gl = Reflect.apply(original, this, [
        kind,
        ...args,
      ]) as WebGL2RenderingContext | null;
      if (kind === "webgl2" && gl && !Reflect.get(gl, "probed")) {
        Reflect.set(gl, "probed", true);
        const upload = gl.bufferSubData.bind(gl);
        const submit = gl.fenceSync.bind(gl);
        const wait = gl.clientWaitSync.bind(gl);
        let uploads = 0;
        let submissions = 0;
        let polls = 0;
        const fences: WebGLSync[] = [];
        // The renderer deletes a fence once it saw its frame completed.
        const completed = (fence: WebGLSync | undefined) =>
          fence !== undefined &&
          (!gl.isSync(fence) ||
            gl.getSyncParameter(fence, gl.SYNC_STATUS) === gl.SIGNALED);
        // The first frame after the release can still show the view before
        // Home. Wait until the client painted the view at another place, then
        // until that frame is completed: no frame is unfinished, or two later
        // ones, the most that can queue, are completed as well.
        Reflect.set(window, "view-drawn", async (left: string) => {
          const painted = () => {
            const map = document.getElementById("minimap")?.dataset;
            const scene = document.getElementById("scene")?.dataset;
            return (
              `${map?.["cameraX"]},${map?.["cameraY"]}` !== left &&
              scene?.["viewPainted"] === "true"
            );
          };
          while (!painted()) await new Promise(requestAnimationFrame);
          const frame = fences.length - 1;
          while (!fences.every(completed) && !completed(fences[frame + 2])) {
            await new Promise(requestAnimationFrame);
          }
        });
        gl.bufferSubData = ((...values: Parameters<typeof upload>) => {
          Reflect.set(window, "frame-uploads", ++uploads);
          return upload(...values);
        }) as typeof gl.bufferSubData;
        // A frame can upload both world instances and contours before its fence.
        gl.fenceSync = (...values) => {
          const fence = submit(...values);
          if (fence) {
            fences.push(fence);
            Reflect.set(window, "frame-submissions", ++submissions);
          }
          return fence;
        };
        // The renderer polls its oldest fence once per draw attempt, so this
        // counts attempts made while earlier frames are still unfinished.
        gl.clientWaitSync = (...values) => {
          Reflect.set(window, "frame-polls", ++polls);
          return Reflect.get(window, "complete-frames")
            ? wait(...values)
            : gl.TIMEOUT_EXPIRED;
        };
      }
      return gl;
    } as typeof original;
  });
  await page.goto("/?play=1#renderer=webgl2");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.mouse.move(600, 300);
  const uploads = () =>
    page.evaluate(() => (Reflect.get(window, "frame-uploads") as number) ?? 0);
  const submissions = () =>
    page.evaluate(() => Number(Reflect.get(window, "frame-submissions") ?? 0));
  const polls = () =>
    page.evaluate(() => (Reflect.get(window, "frame-polls") as number) ?? 0);
  const camera = () => page.locator("#minimap").getAttribute("data-camera-x");
  // The renderer draws only when the scene changed and its art is resident, so
  // a camera that keeps moving can starve a slow runner of further draws. Pan
  // in short holds and let the view settle: each settled view draws, or is
  // refused once two frames are unfinished.
  // Alternate direction so repeated pans cannot stop at the map edge.
  let direction = "ArrowRight";
  const pan = async () => {
    const before = await camera();
    await page.keyboard.down(direction);
    try {
      await expect.poll(camera).not.toBe(before);
    } finally {
      await page.keyboard.up(direction);
    }
    direction = direction === "ArrowRight" ? "ArrowLeft" : "ArrowRight";
  };
  await expect.poll(submissions, { timeout: 60_000 }).toBeGreaterThan(0);
  expect(await uploads()).toBeGreaterThan(0);
  // A loaded software renderer may not reach a second draw at all, so the bound
  // is asserted as a ceiling. A fast runner reaches it and must then refuse.
  const deadline = Date.now() + 30_000;
  while ((await submissions()) < 2 && Date.now() < deadline) await pan();
  const reached = await submissions();
  expect(reached).toBeLessThanOrEqual(2);
  const queuedUploads = reached === 2 ? await uploads() : null;
  if (reached === 2) {
    // Further scene changes reach the renderer while both frames are
    // unfinished. It must poll the fences, refuse, and upload nothing.
    const attempts = await polls();
    await expect
      .poll(
        async () => {
          await pan();
          return (await polls()) - attempts;
        },
        { timeout: 60_000 },
      )
      .toBeGreaterThan(0);
  }
  await page.evaluate(async () => {
    for (let frame = 0; frame < 12; frame++) {
      await new Promise(requestAnimationFrame);
    }
  });
  expect(await submissions()).toBeLessThanOrEqual(2);
  const beforeCompletion = await uploads();
  if (queuedUploads !== null) expect(beforeCompletion).toBe(queuedUploads);
  // The minimap shows the camera with a delay: read it once the last pan is in.
  await freshHud(page);
  const left = await page.locator("#minimap").evaluate((map) => {
    const { cameraX, cameraY } = (map as HTMLElement).dataset;
    return `${cameraX},${cameraY}`;
  });
  await page.evaluate(() => Reflect.set(window, "complete-frames", true));
  await page.keyboard.press("Home");
  await expect.poll(uploads).toBeGreaterThan(beforeCompletion);
  const scene = page.locator("#scene");
  await expect(scene).toBeVisible();
  await expect(scene).toHaveCSS("opacity", "1");
  await expect(page.locator("#strategic-scene")).toBeHidden();
  // Reading pixels blocks the page until the GPU has done all queued work. In
  // software the view at Home can take over ten seconds, so wait for its frame.
  await page.evaluate(
    (before) =>
      (Reflect.get(window, "view-drawn") as (left: string) => Promise<void>)(
        before,
      ),
    left,
  );
  await expect.poll(() => retainedBluePixels(scene)).toBeGreaterThan(10);
});

test("leaving the game retires its WebGPU device before browser teardown", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  await page.addInitScript(() => {
    const prototype = (
      Reflect.get(window, "GPUDevice") as {
        prototype: { destroy(): void };
      }
    ).prototype;
    const destroy = prototype.destroy;
    prototype.destroy = function () {
      sessionStorage.setItem("page-device-retired", "true");
      Reflect.apply(destroy, this, []);
    };
  });
  await page.goto("/?play=1");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgpu",
  );
  await expect
    .poll(() => bluePixels(page.locator("#scene")))
    .toBeGreaterThan(10);
  await page.goto("/diagnostics.html");
  await expect(page).toHaveURL(/\/diagnostics\.html$/);
  expect(
    await page.evaluate(() => sessionStorage.getItem("page-device-retired")),
  ).toBe("true");
});
