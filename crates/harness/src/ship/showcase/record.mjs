// Records a showcase plan (plan.json, written by `aoe-harness showcase`) in one
// Playwright take: title cards and scripted terminals are drawn in-page;
// browser scenes film the app under development, each on the one origin of its
// build (plan.origins: the pull request's app and, for before scenes, the app
// before the change): every other request and WebSocket is aborted
// (AppOrigin::allows). The container has no network: each origin's port on
// 127.0.0.1 is a local server piping every connection to that origin's socket,
// which the harness forwards to that app alone (bridge.rs), so WebRTC, DNS and
// other addresses reach nothing.
// Cards, terminals and the other rendered scenes (scenes.mjs) hold the screen for their planned duration, counted from
// after the page is drawn; a browser scene holds for its `seconds` after its
// last step, however long the steps took. Writes silent.webm and timings.json: the blank lead-in and each
// scene's actual on-screen length, page loading included, in milliseconds,
// which the audio track is padded to.
import { waitForView, navigateScene } from "./readiness.mjs";
import { chromium } from "playwright";
import { constants, copyFileSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { createConnection, createServer } from "node:net";
import { SCENE_STYLE, agentSession, api, compare, timing } from "./scenes.mjs";
import { runScript } from "./steps.mjs";

const plan = JSON.parse(readFileSync("plan.json", "utf8"));
const origins = plan.origins;
const views = Array(plan.scenes.length).fill(null);
const dir = process.cwd();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const escape = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

const STYLE = `
:root { --bg:#0d1117; --panel:#161b22; --fg:#e6edf3; --dim:#8b949e; --red:#ff7b72; --green:#7ee787; --blue:#79c0ff; }
html,body { margin:0; height:100%; background:var(--bg); color:var(--fg); font-family:"DejaVu Sans Mono",monospace; }
.stage { position:absolute; inset:0; display:flex; flex-direction:column; padding:36px 56px; box-sizing:border-box; }
.card { margin:auto; text-align:center; font-family:"DejaVu Sans",sans-serif; }
.card h1 { font-size:46px; margin:0 0 18px; } .card p { font-size:24px; color:var(--dim); margin:8px 0; }
.tag { display:inline-block; padding:6px 16px; border-radius:20px; font-family:"DejaVu Sans",sans-serif; font-size:22px; font-weight:bold; margin-bottom:14px; }
.before { background:#3d1418; color:var(--red); } .after { background:#12301b; color:var(--green); } .neutral { background:#1f2a3a; color:var(--blue); }
.caption { font-family:"DejaVu Sans",sans-serif; font-size:26px; margin:0 0 14px; }
.term { flex:1; background:var(--panel); border-radius:12px; padding:22px 26px; font-size:19px; line-height:1.55; white-space:pre-wrap; overflow:hidden; border:1px solid #30363d; }
.cmd { color:var(--blue); } .dim { color:var(--dim); } .bad { color:var(--red); } .good { color:var(--green); }${SCENE_STYLE}`;

const TAGS = { before: "BEFORE", after: "AFTER", neutral: "" };

function stage(body) {
  return `<!doctype html><html><head><meta charset="utf-8"><title>${escape(plan.title)}</title><style>${STYLE}</style></head><body>${body}</body></html>`;
}

async function card(page, scene) {
  const lines = (scene.lines ?? []).map((l) => `<p>${escape(l)}</p>`).join("");
  await page.setContent(stage(`<div class="stage"><div class="card"><h1>${escape(scene.heading)}</h1>${lines}</div></div>`));
}

async function terminal(page, scene) {
  if (scene.compare) return compare(page, scene, { stage, escape });
  const tone = scene.tone ?? "neutral";
  const tag = `${TAGS[tone] ? `${TAGS[tone]} · ` : ""}${escape(scene.tag)}`;
  await page.setContent(stage(`<div class="stage"><div><span class="tag ${tone}">${tag}</span></div><div class="caption">${escape(scene.caption)}</div><div class="term" id="t"></div></div>`));
  for (const line of scene.lines) {
    await page.evaluate(async ({ style, text }) => {
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const row = document.createElement("div");
      row.className = style;
      const term = document.getElementById("t");
      term.appendChild(row);
      const follow = () => { term.scrollTop = term.scrollHeight; };
      follow();
      if (style === "cmd") {
        for (const ch of text) { row.textContent += ch; follow(); await sleep(22); }
        await sleep(500);
      } else {
        row.textContent = text;
        follow();
        await sleep(text ? 650 : 200);
      }
    }, line);
  }
}

function within(value, prefix) {
  try {
    return new URL(value).href.startsWith(prefix);
  } catch {
    return false;
  }
}

// Serve one origin's port inside the container by piping every connection to
// its bridged Unix socket; nothing else is reachable.
async function bridge(origin) {
  const sockets = new Set();
  const server = createServer((client) => {
    const upstream = createConnection(origin.socket);
    sockets.add(client).add(upstream);
    const close = () => { client.destroy(); upstream.destroy(); sockets.delete(client); sockets.delete(upstream); };
    for (const end of [client, upstream]) { end.on("error", close); end.on("close", close); }
    client.pipe(upstream).pipe(client);
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(Number(new URL(origin.http).port || 80), "127.0.0.1", resolve);
  });
  return () => { server.close(); for (const socket of sockets) socket.destroy(); };
}

// The browser scene's caption and build tag, drawn again on every document the
// main frame commits, so a navigation within the app keeps them.
let caption = null;
// The one origin the scene on screen may reach; none for cards and terminals.
let current = null;
let previousScene = null;

function overlay({ text, label, build }) {
  const draw = () => {
    document.getElementById("showcase-caption")?.remove();
    document.getElementById("showcase-build")?.remove();
    if (label !== null) {
      const tag = document.createElement("div");
      tag.id = "showcase-build";
      tag.textContent = label;
      const [background, color] = build === "before" ? ["#3d1418", "#ff7b72"] : ["#12301b", "#7ee787"];
      Object.assign(tag.style, { position: "fixed", left: "16px", top: "16px", padding: "6px 16px", borderRadius: "20px", background, color, font: 'bold 20px "DejaVu Sans",sans-serif', zIndex: 2147483647, pointerEvents: "none" });
      document.body.appendChild(tag);
    }
    const el = document.createElement("div");
    el.id = "showcase-caption";
    el.textContent = text;
    Object.assign(el.style, { position: "fixed", left: 0, right: 0, bottom: 0, padding: "12px 24px", background: "rgba(13,17,23,.85)", color: "#e6edf3", font: '24px "DejaVu Sans",sans-serif', zIndex: 2147483647, pointerEvents: "none" });
    document.body.appendChild(el);
  };
  if (document.body) draw();
  else document.addEventListener("DOMContentLoaded", draw, { once: true });
}

// Load the scene's build of the app, then caption it; loading is measured,
// not planned.
async function open(page, scene) {
  current = origins.find((origin) => origin.build === scene.build) ?? null;
  caption = { text: scene.caption, label: scene.label ?? null, build: scene.build };
  const loadStarted = Date.now();
  const navigation = await navigateScene(page, scene, previousScene);
  await page.evaluate(overlay, caption);
  console.log("showcase-phase page_load_ms", Date.now() - loadStarted, "navigation", navigation);
  const target = new URL(scene.url);
  const camera = new URLSearchParams(target.hash.slice(1));
  if (scene.view || (target.pathname === "/" && ["x", "y", "zoom"].some((key) => camera.has(key)))) {
    const settleStarted = Date.now();
    const observed = await waitForView(page, scene.view);
    views[plan.scenes.indexOf(scene)] = observed;
    console.log("showcase-phase settle_ms", Date.now() - settleStarted);
  }
}

async function steps(page, scene) {
  for (const [index, step] of (scene.steps ?? []).entries()) {
    const script = scene.scripts?.[index];
    if (script) await runScript(page, script, index + 1);
    else if ("click" in step) await page.click(step.click, { timeout: 10_000 });
    else if ("click_at" in step) {
      const { selector, x, y, button } = step.click_at;
      await page.click(selector, { position: { x, y }, button, timeout: 10_000 });
    } else if ("click_with" in step) {
      const { selector, modifiers } = step.click_with;
      await page.click(selector, { modifiers, timeout: 10_000 });
    } else if ("drag" in step) {
      const { selector, from, to } = step.drag;
      const box = await page.locator(selector).boundingBox({ timeout: 10_000 });
      if (!box) throw new Error(`drag: ${selector} has no box`);
      // Both points must lie on the element and on the page, or the mouse
      // would act on whatever is there instead.
      const view = page.viewportSize();
      for (const [name, point] of [["from", from], ["to", to]]) {
        const x = box.x + point.x;
        const y = box.y + point.y;
        const onElement = point.x < box.width && point.y < box.height;
        const onPage = x >= 0 && y >= 0 && x < view.width && y < view.height;
        if (!onElement || !onPage) {
          throw new Error(
            `drag: ${name} (${point.x}, ${point.y}) is outside ${selector} ` +
              `(${Math.round(box.width)}×${Math.round(box.height)} CSS px) on the ` +
              `${view.width}×${view.height} page`,
          );
        }
      }
      await page.mouse.move(box.x + from.x, box.y + from.y);
      await page.mouse.down();
      await page.mouse.move(box.x + to.x, box.y + to.y, { steps: 8 });
      await page.mouse.up();
    } else if ("wheel" in step) {
      const { selector, x, y, delta_y } = step.wheel;
      await page.hover(selector, { position: { x, y }, timeout: 10_000 });
      await page.mouse.wheel(0, delta_y);
    } else if ("select" in step) {
      await page.selectOption(step.select.selector, step.select.value, { timeout: 10_000 });
    }
    else if ("key" in step) await page.keyboard.press(step.key);
    else if ("text" in step) await page.keyboard.type(step.text, { delay: 22 });
    else if ("wait_ms" in step) {
      const started = Date.now();
      await sleep(step.wait_ms);
      console.log("showcase-phase explicit_wait_ms", Date.now() - started);
    }
  }
}

const unbridges = [];
for (const origin of origins) unbridges.push(await bridge(origin));
const unbridge = () => { for (const close of unbridges) close(); };
// Same software WebGPU flags as the `webgpu` project in browser/playwright.config.ts.
const WEBGPU_ARGS = [
  "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--enable-unsafe-webgpu",
  "--ignore-gpu-blocklist", "--enable-gpu", "--enable-features=Vulkan",
  "--use-vulkan=swiftshader", "--use-webgpu-adapter=swiftshader", "--disable-vulkan-surface",
  "--run-all-compositor-stages-before-draw",
];
const browser = await chromium.launch(plan.renderer === "webgpu" ? { args: WEBGPU_ARGS } : {});
const context = await browser.newContext({
  // `large` films a desktop-sized page; the video stays 1280×720.
  viewport: plan.viewport === "large" ? { width: 1920, height: 1080 } : { width: 1280, height: 720 },
  recordVideo: { dir, size: { width: 1280, height: 720 } },
  serviceWorkers: "block",
});
await context.addInitScript(() => {
  if (new URLSearchParams(location.hash.slice(1)).get("renderer") === "webgl2") {
    Object.defineProperty(navigator, "gpu", { value: undefined });
  }
});
await context.route("**/*", async (route) => {
  const url = route.request().url();
  if (url === "about:blank" || url.startsWith("data:")) await route.continue();
  else if (current !== null && within(url, current.http)) await route.continue();
  else await route.abort("blockedbyclient");
});
await context.routeWebSocket(/.*/, async (ws) => {
  if (current !== null && within(ws.url(), current.ws)) ws.connectToServer();
  else await ws.close();
});
const started = Date.now();
const page = await context.newPage();
page.on("framenavigated", (frame) => {
  if (frame === page.mainFrame() && caption !== null) frame.evaluate(overlay, caption).catch(() => {});
});
const timings = { lead_in_ms: null, scenes_ms: [] };
for (const scene of plan.scenes) {
  const sceneStart = Date.now();
  if (timings.lead_in_ms === null) timings.lead_in_ms = sceneStart - started;
  if (scene.kind === "browser") await open(page, scene);
  else {
    caption = null;
    current = null;
    if (page.url() !== "about:blank") await page.goto("about:blank");
  }
  const begin = Date.now();
  if (scene.kind === "card") await card(page, scene);
  else if (scene.kind === "terminal") await terminal(page, scene);
  else if (scene.kind === "timing") await timing(page, scene, { stage, escape });
  else if (scene.kind === "api") await api(page, scene, { stage, escape });
  else if (scene.kind === "agent-session") await agentSession(page, scene, { stage, escape });
  else await steps(page, scene);
  const left = scene.duration_ms - (Date.now() - begin);
  // A browser scene's `seconds` start after its last step, never eaten by a
  // slow one; it still lasts until its planned (voice-covering) length.
  const hold = scene.kind === "browser" ? Math.max(scene.seconds * 1000, left) : left;
  if (hold > 0) await sleep(hold);
  timings.scenes_ms.push(Date.now() - sceneStart);
  console.log("showcase-phase scene_ms", Date.now() - sceneStart, "hold_ms", hold);
  previousScene = scene;
}
const video = page.video();
await context.close();
await browser.close();
unbridge();
const videoPath = await video.path();
copyFileSync(videoPath, `${dir}/silent.webm`, constants.COPYFILE_EXCL);
unlinkSync(videoPath);
writeFileSync(`${dir}/timings.json`, JSON.stringify(timings), { flag: "wx" });

writeFileSync(`${dir}/views.json`, JSON.stringify(views), { flag: "wx" });
