/* global window, document, navigator, performance, requestAnimationFrame, PerformanceObserver */
// Frame intervals of a real skirmish while the camera zooms between the
// detailed view and the strategic view and back (docs/performance/client-zoom.md).
// Usage: node bench/zoom.mjs <server url> <report.json> [cycles] [client pkg dir]
import { chromium } from "@playwright/test";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { URL } from "node:url";

const [url, outputPath, cycleArg = "3", pkg, profileFlag] =
  process.argv.slice(2);
const cycles = Number(cycleArg);
const STAGES = [
  "update",
  "interpolation",
  "culling",
  "terrain",
  "sprites",
  "ui",
  "t_samples",
  "t_foundations",
  "t_mesh",
  "t_decoration",
  "native_streaming",
];
const viewport = { width: 1280, height: 720 };
const browser = await chromium.launch({
  headless: true,
  args: [
    "--no-sandbox",
    "--use-angle=swiftshader",
    "--enable-unsafe-swiftshader",
  ],
});
const report = {
  url,
  cycles,
  viewport,
  chromium: browser.version(),
  phases: [],
};
try {
  const page = await (
    await browser.newContext({ viewport, deviceScaleFactor: 1 })
  ).newPage();
  page.setDefaultTimeout(900000);
  page.on("pageerror", (error) =>
    process.stderr.write(`${error.stack ?? error}\n`),
  );
  page.on(
    "console",
    (m) =>
      (m.type() === "error" || process.env.ZOOM_DEBUG) &&
      process.stderr.write(`${m.text()}\n`),
  );
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "gpu", { value: undefined });
  });
  if (pkg) {
    await page.route("**/pkg/**", async (route) => {
      const suffix = new URL(route.request().url()).pathname.slice(
        "/pkg/".length,
      );
      if (suffix === "content.json" || suffix.endsWith(".wgsl"))
        return route.continue();
      const file = path.resolve(pkg, suffix);
      if (!file.startsWith(path.resolve(pkg) + path.sep))
        throw new Error("invalid package URL");
      await route.fulfill({
        path: file,
        contentType: file.endsWith(".wasm")
          ? "application/wasm"
          : "text/javascript",
      });
    });
  }
  await page.goto(url + "/?play=1");
  await page.waitForFunction(() =>
    window.localStorage.getItem("aoeworld.resume-token"),
  );
  const token = await page.evaluate(() =>
    window.localStorage.getItem("aoeworld.resume-token"),
  );
  const api = async (endpoint, options = {}) => {
    const response = await page.request.fetch(url + endpoint, {
      timeout: 600000,
      ...options,
    });
    if (!response.ok())
      throw new Error(
        `${endpoint}: ${response.status()} ${await response.text()}`,
      );
    return response.json();
  };
  const jobs = await api("/maps/jobs");
  const job = jobs.find((j) => j.state === "completed" && j.content_hash);
  if (!job) throw new Error("no completed map job on the server");
  const started = await api("/skirmish", {
    method: "POST",
    data: { map_hash: job.content_hash, opponents: 3 },
    headers: { "x-aoeworld-controller-token": token },
  });
  for (;;) {
    const status = await api("/skirmish");
    if (status.id !== started.id)
      throw new Error("benchmark match was replaced");
    if (status.phase === "ready") break;
    if (["failed", "cancelled", "stopped"].includes(status.phase))
      throw new Error(JSON.stringify(status));
    await page.waitForTimeout(500);
  }
  report.map = job.content_hash;
  await page.goto(url + "/?play=1");
  await page.waitForSelector("#scene");
  const settled = () =>
    page.waitForFunction(() => {
      const s = document.querySelector("#scene").dataset;
      return (
        s.connected === "true" &&
        s.chunksPending === "0" &&
        s.viewPainted === "true"
      );
    });
  await settled();
  await page.keyboard.press("h");
  await page.keyboard.press("Escape");
  await settled();
  await page.evaluate(() => window.aoeNavigation?.strategic?.skipReveal?.());
  await page.mouse.move(viewport.width / 2, viewport.height / 2);
  // Zoom to a fixed close view first (1.0), then record.
  await page.evaluate(() => {
    window.aoePerformance?.enable(true);
    const frames = [];
    // Stage spans of the callback in flight: section n starts, n + 7 ends.
    // Sections 30 to 33 and 55 only exist in a frame-bench client build.
    const stageNames = {
      7: "update",
      8: "interpolation",
      9: "culling",
      10: "terrain",
      11: "sprites",
      12: "ui",
      30: "t_samples",
      31: "t_foundations",
      32: "t_mesh",
      33: "t_decoration",
      55: "native_streaming",
    };
    const open = {};
    let stages = {};
    let waits = {};
    const perfApi = window.aoePerformance;
    if (perfApi?.mark) {
      const original = perfApi.mark;
      perfApi.mark = function (section) {
        const at = performance.now();
        if (section === 60) waits.gpu_queue = 1;
        if (section === 61) waits.terrain = 1;
        if (section === 63) waits.native_art = 1;
        if (stageNames[section]) open[section] = at;
        else if (stageNames[section - 7] && open[section - 7] !== undefined) {
          const name = stageNames[section - 7];
          stages[name] = (stages[name] ?? 0) + at - open[section - 7];
          open[section - 7] = undefined;
        }
        return original.call(this, section);
      };
    }
    const longTasks = [];
    let phase = "warmup";
    let last = performance.now();
    new PerformanceObserver((list) => {
      for (const e of list.getEntries())
        longTasks.push([phase, e.startTime, e.duration]);
    }).observe({ entryTypes: ["longtask"] });
    const tick = (now) => {
      const perf = window.aoePerformance;
      const cpu = perf?.cpuMs ?? {};
      frames.push([
        phase,
        now,
        now - last,
        document.querySelector("#scene").dataset.frame,
        [cpu.decode, cpu.upload, cpu.draw, cpu.ui],
        stages,
        waits,
      ]);
      stages = {};
      waits = {};
      last = now;
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    window.__zoom = {
      frames,
      longTasks,
      phase: (name) => (phase = name),
      zoom: () => Number(document.querySelector("#minimap").dataset.zoom),
    };
  });
  const sleep = (ms) => page.waitForTimeout(ms);
  async function zoomTo(target) {
    for (let guard = 0; guard < 80; guard++) {
      const now = await page.evaluate(() => window.__zoom.zoom());
      if (Math.abs(Math.log(now / target)) < 0.08) return;
      await page.mouse.wheel(0, now > target ? 100 : -100);
      await sleep(45);
    }
  }
  const phase = (name) => page.evaluate((n) => window.__zoom.phase(n), name);
  const cdp = profileFlag ? await page.context().newCDPSession(page) : null;
  const self = new Map();
  const inclusive = new Map();
  async function profile(on) {
    if (!cdp) return;
    if (on) {
      await cdp.send("Profiler.enable");
      await cdp.send("Profiler.setSamplingInterval", { interval: 200 });
      await cdp.send("Profiler.start");
      return;
    }
    const { profile: p } = await cdp.send("Profiler.stop");
    const nodes = new Map(p.nodes.map((n) => [n.id, n]));
    const parent = new Map();
    for (const n of p.nodes)
      for (const c of n.children ?? []) parent.set(c, n.id);
    p.samples.forEach((id, i) => {
      const seen = new Set();
      for (let at = id; at !== undefined; at = parent.get(at)) {
        const f = nodes.get(at).callFrame;
        const name = f.functionName.replace(/\[[0-9a-f]{16}\]/g, "");
        if (!seen.has(name)) {
          seen.add(name);
          inclusive.set(
            name,
            (inclusive.get(name) ?? 0) + (p.timeDeltas[i] ?? 0) / 1000,
          );
        }
      }
      const f = nodes.get(id).callFrame;
      const key = `${f.functionName || "(anon)"} ${f.url.split("/").pop()}:${f.lineNumber}`;
      self.set(key, (self.get(key) ?? 0) + (p.timeDeltas[i] ?? 0) / 1000);
    });
  }
  await phase("warmup");
  await zoomTo(1);
  await sleep(4000);
  for (let i = 0; i < cycles; i++) {
    await phase("near_hold");
    await sleep(3000);
    await phase("zoom_out");
    await profile(true);
    await zoomTo(0.04);
    await phase("far_hold");
    await sleep(3000);
    await phase("zoom_in");
    await zoomTo(1);
    await phase("near_after");
    await profile(false);
    await sleep(3000);
  }
  await phase("done");
  const raw = await page.evaluate(() => ({
    frames: window.__zoom.frames,
    longTasks: window.__zoom.longTasks,
    perf: window.aoePerformance
      ? JSON.parse(
          JSON.stringify({
            frameMs: window.aoePerformance.frameMs,
            cpuMs: window.aoePerformance.cpuMs,
          }),
        )
      : null,
  }));
  const rank = (values, q) => {
    const sorted = [...values].sort((a, b) => a - b);
    return sorted.length
      ? sorted[Math.min(sorted.length - 1, Math.ceil(q * sorted.length) - 1)]
      : null;
  };
  for (const name of [
    "near_hold",
    "zoom_out",
    "far_hold",
    "zoom_in",
    "near_after",
  ]) {
    const rows = raw.frames.filter((f) => f[0] === name);
    const ms = rows.map((f) => f[2]);
    const painted = rows.length
      ? Number(rows.at(-1)[3]) - Number(rows[0][3])
      : 0;
    const tasks = raw.longTasks.filter((t) => t[0] === name).map((t) => t[2]);
    report.phases.push({
      name,
      callbacks: ms.length,
      painted,
      p50: rank(ms, 0.5),
      p95: rank(ms, 0.95),
      p99: rank(ms, 0.99),
      max: Math.max(0, ...ms),
      cpuDrawMax: Math.max(0, ...rows.map((f) => f[4][2] ?? 0)),
      cpuDrawP95: rank(
        rows.map((f) => f[4][2] ?? 0),
        0.95,
      ),
      stageMax: Object.fromEntries(
        STAGES.map((k) => [k, Math.max(0, ...rows.map((f) => f[5]?.[k] ?? 0))]),
      ),
      stageP95: Object.fromEntries(
        STAGES.map((k) => [
          k,
          rank(
            rows.map((f) => f[5]?.[k] ?? 0),
            0.95,
          ),
        ]),
      ),
      waiting: Object.fromEntries(
        ["gpu_queue", "terrain", "native_art"].map((k) => [
          k,
          rows.filter((f) => f[6]?.[k]).length,
        ]),
      ),
      cpuUploadMax: Math.max(0, ...rows.map((f) => f[4][1] ?? 0)),
      over100: ms.filter((v) => v > 100).length,
      longTasks: tasks.length,
      longTaskMax: Math.max(0, ...tasks),
    });
  }
  report.profile = [...self].sort((a, b) => b[1] - a[1]).slice(0, 40);
  if (cdp)
    for (const [name, ms] of report.profile.slice(0, 25))
      process.stdout.write(`  ${ms.toFixed(0).padStart(6)} ms ${name}\n`);
  report.inclusive = [...inclusive].sort((a, b) => b[1] - a[1]).slice(0, 80);
  if (cdp)
    for (const [name, ms] of report.inclusive.slice(0, 45))
      process.stdout.write(
        `  inc ${ms.toFixed(0).padStart(6)} ms ${name.slice(0, 140)}\n`,
      );
  report.frames = raw.frames;
  report.longTasks = raw.longTasks;
  report.aoePerformance = raw.perf;
  await fs.writeFile(outputPath, JSON.stringify(report));
  for (const p of report.phases) {
    process.stdout.write(
      `${p.name.padEnd(11)} n=${p.callbacks} painted=${p.painted} p50=${p.p50?.toFixed(1)} p95=${p.p95?.toFixed(1)} max=${p.max.toFixed(1)} >100ms=${p.over100} longtasks=${p.longTasks} (max ${p.longTaskMax.toFixed(0)}) cpu.draw p95/max=${p.cpuDrawP95?.toFixed(1)}/${p.cpuDrawMax.toFixed(1)} upload max=${p.cpuUploadMax.toFixed(1)}\n    waiting callbacks ${JSON.stringify(p.waiting)}\n    stage p95 ${JSON.stringify(p.stageP95, (k, v) => (typeof v === "number" ? Math.round(v * 10) / 10 : v))}\n`,
    );
  }
} finally {
  await browser.close();
}
