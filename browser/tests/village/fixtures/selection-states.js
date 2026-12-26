/* global window, document, setTimeout, getComputedStyle, NodeFilter, innerWidth, innerHeight */
(async () => {
  const $ = (s) => document.querySelector(s);
  // In-page helpers for selection-fit.play.spec.ts: they put the selection panel into each
  // state that can overflow and measure it. Real HUD writes are muted so the state stays.
  const ui = await import("/interface/ui-art.js");
  const grid = await import("/interface/selection-grid.js");
  const H = (window.__h = {});
  const O = {};
  for (const [obj, fns] of [
    ["aoeInterface", ["numeric", "details"]],
    ["aoeGeneral", ["update"]],
    ["aoeGarrison", ["update"]],
    ["aoeSteward", ["update"]],
    ["aoeVassal", ["update"]],
    ["aoeGovernor", ["update"]],
    ["aoeAbbot", ["update"]],
    ["aoeRanger", ["update"]],
    ["aoeBuildings", ["update", "selection", "resource", "preview"]],
  ])
    for (const fn of fns) {
      O[obj + "." + fn] = window[obj][fn].bind(window[obj]);
      window[obj][fn] = () => {};
    }
  const frames = () => new Promise((r) => setTimeout(r, 120));
  const tint = ui.playerTint(0, true);
  const clearAll = () => {
    O["aoeGeneral.update"]([]);
    O["aoeGarrison.update"]([0, 0]);
    O["aoeSteward.update"]([], "", []);
    O["aoeVassal.update"]([], "", "", "");
    O["aoeGovernor.update"]("", [], false);
    O["aoeAbbot.update"]("", false);
    O["aoeRanger.update"]("", false);
    for (const id of [
      "building-panel",
      "production",
      "garrison-panel",
      "steward-status",
      "steward-controls",
      "vassal-panel",
      "governor-panel",
      "abbot-panel",
      "ranger-panel",
      "general-panel",
    ])
      $("#" + id).hidden = true;
    $("#selected-icons").replaceChildren();
    $("#production-queue").replaceChildren();
    for (const id of ["farm-reseed-queue", "construction-progress"])
      $("#" + id).hidden = true;
    $("#market-prices").textContent = "";
    $("#unit-hp").hidden = true;
    $("#unit-combat").hidden = true;
    $("#selection-health").hidden = true;
    $("#selection-load").textContent = "";
  };
  const setSel = (count, kind, name, o = {}) => {
    clearAll();
    const s = $("#selection");
    s.dataset.count = String(count);
    s.dataset.kind = kind;
    s.dataset.owned = "true";
    $("#selection-empty").hidden = true;
    $("#selection-content").hidden = false;
    $("#selection-name").textContent = name;
    $("#selection-task").textContent = o.task ?? "";
    $("#selection-load").textContent = o.load ?? "";
    $("#selection-owner").textContent = "Your village";
    if (count === 1)
      $("#selection-portrait").innerHTML = ui.entityIcon(kind, tint);
    if (o.unit) {
      $("#unit-hp").hidden = false;
      $("#unit-combat").hidden = false;
      $("#selection-health").hidden = false;
      $("#unit-hp").textContent = "40 / 40 HP";
      $("#unit-combat").textContent = "Attack 4 · Armour 0 / 0 · Range 0";
    }
  };
  const mixes = {
    villagers: ["Villager"],
    mixed: [
      "Villager",
      "Militia",
      "Archer",
      "Spearman",
      "Skirmisher",
      "Scout",
      "ManAtArms",
    ],
    many: [
      "Villager",
      "Militia",
      "Archer",
      "Spearman",
      "Skirmisher",
      "Scout",
      "ManAtArms",
      "Knight",
      "Galley",
      "FishingShip",
      "Sheep",
      "Deer",
    ],
  };
  H.multi = async (n, mix = "mixed") => {
    const kinds = mixes[mix];
    setSel(n, kinds[0], `${n} units selected`, {
      task: "Right-click to give this group an order",
    });
    const units = Array.from({ length: n }, (_, i) => ({
      id: i + 1,
      kind: kinds[i % kinds.length],
      name: kinds[i % kinds.length],
      tint,
    }));
    grid.renderSelectionIcons($("#selected-icons"), units, ui.entityIcon);
    await frames();
  };
  H.unit = async () => {
    setSel(1, "Villager", "Villager", {
      task: "Gathering food",
      load: "Carrying 12/20 food",
      unit: true,
    });
    await frames();
  };
  const squads = (n) => {
    const a = [];
    for (let i = 0; i < n; i++)
      a.push(100 + i, i % 4, [20, 15, 10, 5][i % 4] - (i % 3), i % 4);
    return a;
  };
  H.general = async (mode = "captain", n = 10) => {
    setSel(1, "General", "General", { task: "Marching", load: "", unit: true });
    O["aoeGeneral.update"]([
      11,
      200,
      1,
      0,
      0,
      20,
      30,
      30,
      10,
      10,
      60,
      60,
      40,
      20,
      20,
      n,
      ...squads(n),
    ]);
    $("#general-" + mode).click();
    await frames();
  };
  H.steward = async () => {
    setSel(1, "Steward", "Steward", { task: "Managing", unit: true });
    O["aoeSteward.update"](
      [],
      "Steward: 23 villagers · food 40% wood 30% gold 20% stone 10% · cap 100 · training on",
      new Uint8Array([1, 40, 30, 20, 10, 100, 1]),
    );
    await frames();
  };
  H.governor = async () => {
    setSel(1, "TownCenter", "Town Center", {
      task: "Governing",
      load: "Resource drop-off",
    });
    $("#building-panel").hidden = false;
    $("#building-hp").textContent = "2400 / 2400 HP";
    $("#building-status").textContent = "Complete";
    O["aoeGovernor.update"](
      "Province 7 · Stewards 9/6 · Vassals 1 · focus food 40 wood 30 gold 20 stone 10 · held by the King",
      new Uint8Array([40, 30, 20, 10]),
      true,
    );
    await frames();
  };
  // A full province: many towns with seats, vacant seats and a Vassal (#2281).
  H.governorProvince = async (towns = 14) => {
    await H.governor();
    const list = Array.from({ length: towns }, (_, i) => ({
      ...{ id: 100 + i * 10, seated: i % 3 !== 2, training: i === 4 },
      ...{ managed: 12 + (i % 5), cap: 20, weights: [40, 30, 20, 10] },
      ...{ complete: true, queueFree: i % 2 === 0, x: 20 + i * 7 },
      ...{ y: 30 + i * 3, wait: i % 4 === 0 ? "waiting for villagers" : null },
    }));
    const stewards = list.filter((town) => town.seated).length;
    const counts = { province: 7, capacity: 12, stewards, vassals: 4 };
    const vassal = { seated: true, crew: 5, completed: 3, total: 9 };
    O["aoeGovernor.update"](
      `Province 7 · Stewards ${stewards}/12 · Vassals 4 · focus food 40 wood 30 gold 20 stone 10 · held by the King`,
      new Uint8Array([40, 30, 20, 10]),
      true,
      JSON.stringify({
        ...counts,
        towns: list,
        vassal: { ...vassal, castle: 55, next: "Tower at 98, 97" },
        income: [40, 30, 20, 10],
        held: true,
        order: "Food focus",
      }),
    );
    await frames();
  };
  H.governorSteward = async () => {
    await H.governorProvince(14);
    O["aoeSteward.update"]([], "Steward", [1, 40, 30, 20, 10, 100, 1]);
    await frames();
  };
  H.castleGovernor = async () => {
    await H.castle();
    const card = "Province 7 · Stewards 3/6 · Vassals 1 · own judgement";
    O["aoeGovernor.update"](card, [], false);
    await frames();
  };
  H.abbot = async () => {
    setSel(1, "Abbot", "Abbot", { unit: true });
    O["aoeAbbot.update"](
      "Abbot · Monks 10/10 · carrying 3 · serving the town at 128, 96 · held by the King",
      true,
    );
    await frames();
  };
  H.ranger = async () => {
    setSel(1, "Ranger", "Ranger", { unit: true });
    O["aoeRanger.update"](
      "Ranger · Scouts 8/8 · 3 in sight, nearest at 210, 180 · sweeping around 200, 190 · held by the King",
      true,
    );
    await frames();
  };
  H.trainingGroup = async (count) => {
    setSel(count, "Barracks", `Barracks x${count}`);
    grid.renderSelectionIcons(
      $("#selected-icons"),
      Array.from({ length: count }, (_, index) => ({
        id: 40 + index,
        kind: "Barracks",
        name: "Barracks",
        tint,
      })),
      ui.entityIcon,
    );
    // Rebind the real queue presenter after muting HUD updates above.
    const list = $("#training-multi");
    const queue = $("#production-queue");
    list.replaceWith(list.cloneNode(true));
    queue.replaceWith(queue.cloneNode(true));
    const { productionRows } = await import("/interface/menu/production.js");
    const render = productionRows(() => {});
    render(
      { kind: 6 },
      { building: true, count, owned: true },
      {
        queue: null,
        trainingRows: Array.from({ length: count }, (_, index) => ({
          id: 40 + index,
          kind: 6,
          entries: Array.from({ length: 15 }, (_, slot) => [slot + 1, 0, 7]),
        })),
      },
    );
    await frames();
  };
  // Renders one Barracks queue through the real presenter; entries are [slot, low, kind, seconds].
  H.queueTimeline = async (entries) => {
    setSel(1, "Barracks", "Barracks");
    const { productionRows } = await import("/interface/menu/production.js");
    const render = productionRows(() => {});
    render(
      {
        kind: 6,
        progress: 1000,
        waiting: false,
        food: -1,
        hp: 100,
        maxHp: 100,
        market: null,
        reseed: null,
      },
      { building: true, count: 1, owned: true, first: { id: 40 } },
      { queue: { id: 40, elapsed: 0, total: 30, entries }, trainingRows: [] },
    );
    await frames();
  };
  H.tc = async (queue = 15, garrison = 15, steward = false) => {
    setSel(1, "TownCenter", "Town Center", {
      task: "Training",
      load: "Resource drop-off · supports 5 population",
    });
    $("#building-panel").hidden = false;
    $("#building-hp").textContent = "2400 / 2400 HP";
    $("#building-status").textContent = "Complete";
    $("#production").hidden = false;
    $("#production-label").textContent = "Training Villager · 40%";
    $("#production-queue").innerHTML = Array.from(
      { length: queue },
      (_, i) =>
        `<span class="production-slot"><button class="unit-token" title="queued">${i === 1 ? ui.icon("technologies", 1, "technology") : ui.entityIcon("Villager")}</button>${i === 0 ? '<progress max="100" value="40"></progress>' : ""}</span>`,
    ).join("");
    const g = [];
    for (let i = 0; i < garrison; i++)
      g.push(
        i + 1,
        steward && i === 0 ? ui.trainingKinds.indexOf("Steward") : 0,
        25,
        25,
      );
    O["aoeGarrison.update"]([15, 1, 1, 1, ...g]);
    if (steward) {
      O["aoeSteward.update"](
        [],
        "Steward domain active · 15/20 villagers managed · 18 in territory · waiting: villager training is off",
        new Uint8Array([1, 40, 30, 20, 10, 20, 1]),
      );
    }
    await frames();
  };
  H.castle = async () => {
    setSel(1, "Castle", "Castle", {
      task: "Training",
      load: "Supports 20 population",
    });
    $("#building-panel").hidden = false;
    $("#building-hp").textContent = "4800 / 4800 HP";
    $("#building-status").textContent = "Complete";
    $("#production").hidden = false;
    $("#production-queue").innerHTML = Array.from(
      { length: 15 },
      () =>
        `<span class="production-slot"><button class="unit-token">${ui.entityIcon("Archer")}</button></span>`,
    ).join("");
    const g = [];
    for (let i = 0; i < 20; i++) g.push(i + 1, 0, 25, 25);
    O["aoeGarrison.update"]([20, 1, 0, 1, ...g]);
    O["aoeVassal.update"](
      [1, 1, 20, 550, 183, 50, 60, 75, 1, 2],
      "20/20 military · UNDER ATTACK · 1 General(s) responding\nworking",
      "StoneWall at 92, 92\tWatchTower at 98, 97\tBridge at 83, 21\nStoneWall at 77, 32\tRoad at 20, 12\tRoad at 30, 39\nRoad at 20, 40\tStoneGate at 14, 20",
      "Infantry · 8 attacking\nArchers · 3 moving, 5 holding\nCavalry · 4 attacking",
      "6 towers planned, 3 built · 22/40 wall tiles · 2/3 gates · 49-tile radius\n40 road tiles left\n8 builders · cap 10 · 36 new foundations",
    );
    await frames();
  };
  H.market = async () => {
    setSel(1, "Market", "Market", { task: "Building", load: "" });
    $("#building-panel").hidden = false;
    $("#building-hp").textContent = "1800 / 1800 HP";
    $("#building-status").textContent = "Complete";
    $("#market-prices").textContent =
      "Prices per 100: wood 130 · food 90 · stone 160 gold";
    await frames();
  };
  H.foundation = async () => {
    setSel(1, "Farm", "Farm", { task: "Building" });
    $("#building-panel").hidden = false;
    $("#building-hp").textContent = "100 / 100 HP";
    $("#building-status").textContent = "Constructing · 37%";
    $("#construction-progress").hidden = false;
    $("#farm-reseed-queue").hidden = false;
    await frames();
  };
  // Overflow measurement.
  const vis = (el) => {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return (
      r.width > 1.5 &&
      r.height > 1.5 &&
      cs.visibility !== "hidden" &&
      cs.display !== "none" &&
      !el.closest("[hidden]")
    );
  };
  H.measure = () => {
    const out = { scroll: [], clip: [] };
    const root = $("#selection");
    for (const sel of [
      "#selection",
      "#selection-content",
      "#selected-icons",
      "#garrison-units",
      "#general-squads",
      "#general-panel",
      "#steward-controls",
      "#vassal-panel",
      "#production",
      "#production-queue",
      "#building-panel",
    ]) {
      const el = $(sel);
      if (!el || !vis(el)) continue;
      if (
        el.scrollHeight > el.clientHeight + 2 ||
        el.scrollWidth > el.clientWidth + 2
      )
        out.scroll.push(
          `${sel} ${el.scrollWidth}x${el.scrollHeight} > ${el.clientWidth}x${el.clientHeight}`,
        );
    }
    for (const el of $("#selection-content").querySelectorAll("*")) {
      if (!vis(el)) continue;
      if (el.closest("svg") && el.tagName !== "svg") continue;
      const r = el.getBoundingClientRect();
      for (let a = el.parentElement; a && a !== root; a = a.parentElement) {
        const cs = getComputedStyle(a);
        if (cs.overflow === "visible") continue;
        const b = a.getBoundingClientRect();
        if (
          r.bottom > b.bottom + 0.5 ||
          r.right > b.right + 0.5 ||
          r.top < b.top - 0.5 ||
          r.left < b.left - 0.5
        ) {
          out.clip.push(
            `${el.id ? "#" + el.id : el.tagName + "." + el.className} clipped by #${a.id || a.className} (${Math.round(r.bottom - b.bottom)}px down, ${Math.round(r.right - b.right)}px right)`,
          );
          break;
        }
      }
    }
    // Text must stay inside the parchment (the content box), and never be cut off by ellipsis or overflow.
    const box = $("#selection-content").getBoundingClientRect();
    const walker = document.createTreeWalker(
      $("#selection-content"),
      NodeFilter.SHOW_TEXT,
    );
    for (let n; (n = walker.nextNode());) {
      if (!n.textContent.trim() || !n.parentElement || !vis(n.parentElement))
        continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const r of range.getClientRects())
        if (
          r.width > 0 &&
          (r.right > box.right + 0.5 ||
            r.left < box.left - 0.5 ||
            r.bottom > box.bottom + 3 ||
            r.top < box.top - 3)
        ) {
          out.clip.push(
            `text "${n.textContent.trim().slice(0, 30)}" leaves the parchment (${Math.round(r.right - box.right)}px right, ${Math.round(r.bottom - box.bottom)}px down)`,
          );
          break;
        }
    }
    for (const el of $("#selection-content").querySelectorAll("*")) {
      if (
        !vis(el) ||
        getComputedStyle(el).overflow === "visible" ||
        el.id === "selected-icons"
      )
        continue;
      if (el.scrollWidth > el.clientWidth + 2 && el.children.length === 0)
        out.clip.push(
          `#${el.id || el.className} text truncated (${el.scrollWidth} > ${el.clientWidth})`,
        );
    }
    out.clip = [...new Set(out.clip)].slice(0, 8);
    const ic = $("#selected-icons");
    out.icons =
      ic && vis(ic)
        ? {
            layout: ic.dataset.layout,
            token: ic.style.getPropertyValue("--token"),
            tokens: ic.children.length,
            w: ic.clientWidth,
            h: ic.clientHeight,
            minTok: Math.min(
              ...[...ic.children].map((c) => c.getBoundingClientRect().width),
            ),
            rows: new Set(
              [...ic.children].map((c) =>
                Math.round(c.getBoundingClientRect().top),
              ),
            ).size,
            first: ((r) => `${Math.round(r.width)}x${Math.round(r.height)}`)(
              ic.children[0]?.getBoundingClientRect() ?? {
                width: 0,
                height: 0,
              },
            ),
            html: ic.children[0]?.outerHTML.slice(0, 260),
          }
        : null;
    out.viewport = `${innerWidth}x${innerHeight}`;
    out.content = (() => {
      const r = $("#selection-content").getBoundingClientRect();
      return `${Math.round(r.width)}x${Math.round(r.height)}`;
    })();
    return out;
  };
  return "ready";
})();
