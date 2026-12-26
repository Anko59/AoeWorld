/* global window, document */
(async () => {
  const {
    buildingKinds,
    names,
    trainingKinds,
    techKinds,
    techCodes,
    buildingCodes,
  } = await import("/interface/menu/catalog.js");
  const buildings = window.aoeBuildings;
  const catalog = new Float64Array(4000);
  catalog[0] = buildingKinds.length;
  buildingKinds.forEach((kind, code) => {
    catalog.set([code, 0, 0, 1, -1], 1 + code * 15);
  });
  catalog.set([0, 175, 0, 0], 1 + buildingKinds.indexOf("Stable") * 15 + 7);
  const unitStart = 1 + buildingKinds.length * 15;
  catalog[unitStart] = trainingKinds.length;
  trainingKinds.forEach((kind, code) => {
    const soldier = ["Militia", "Archer", "Knight", "Paladin"].includes(kind);
    const rule = soldier ? [1, 1, 60, 0, 75, 0, 5] : [0, 0, 0, 0, 0, 0, 0];
    catalog.set([code, ...rule], unitStart + 1 + code * 8);
  });
  buildings.catalog(catalog);
  let roster = [];
  const fetch = window.fetch;
  window.localStorage.setItem("aoeworld.resume-token", "board");
  window.fetch = (url, options) => {
    if (url !== "/match/combat-statistics") return fetch(url, options);
    const ids = JSON.parse(options.body).selected;
    const records = roster
      .filter(
        (actor) =>
          ids.includes(actor.id) &&
          (!actor.owned || !buildingKinds.includes(actor.kind)),
      )
      .map(({ id, kind }) => ({
        kind,
        kills: id === 41 ? 6 : id === 51 ? 3 : 0,
        razes: id === 41 ? 1 : id === 51 ? 2 : 0,
        dealt_quarters: id === 41 ? 4856 : 4,
        taken_quarters: 1680,
        alive_ticks: 4000,
        kills_by:
          id === 41 ? { Militia: 2, Archer: 2, Knight: 1, Villager: 1 } : {},
      }));
    return window.Promise.resolve(
      window.Response.json({ records, deaths: [] }),
    );
  };
  const select = buildings.selection.bind(buildings);
  const update = buildings.update.bind(buildings);
  const ranger = window.aoeRanger.update.bind(window.aoeRanger);
  const shelter = window.aoeGarrison.update;
  const governor = window.aoeGovernor.update;
  window.aoeGarrison.update([0, 0, 0, 0]);
  window.aoeSteward.update?.([], "", []);
  for (const owner of [
    buildings,
    window.aoeGeneral,
    window.aoeGarrison,
    window.aoeSteward,
    window.aoeGovernor,
    window.aoeVassal,
    window.aoeAbbot,
    window.aoeRanger,
  ])
    owner.update = () => {};
  buildings.selection =
    buildings.resource =
    window.aoeInterface.numeric =
      () => {};
  const kinds = {
    governor: ["TownCenter"],
    garrison: ["TownCenter"],
    blocked: ["Stable"],
    short: ["TownCenter"],
    enemyCastle: ["Castle"],
    enemyUnit: ["Knight"],
    unit: ["Paladin"],
    scout: ["Scout"],
    mixed: ["Militia", "Archer", "Militia", "Knight"],
    training: ["Stable"],
    building: ["Stable"],
    buildings: ["Stable", "Barracks", "Stable"],
    ranger: ["Ranger"],
    villagers: Array(6).fill("Villager"),
  };
  window.showCentre = (state) => {
    const selected = kinds[state].map((kind, index) => ({
      id: state.startsWith("enemy")
        ? 51
        : state === "building"
          ? 42
          : 41 + index,
      kind,
      name: names[kind],
      owned: !state.startsWith("enemy"),
      player: 0,
      colour: 0,
      hp: buildingKinds.includes(kind) ? 1400 : 118,
      maxHp: buildingKinds.includes(kind) ? 1500 : 160,
      tickHz: 10,
      baseAttack: 10,
      reload: 1.9,
      sight: 5,
      bonuses: kind === "Scout" ? [0, 0, 0, 0, 0, 0, 6] : [0, 5, 0, 0, 0, 0, 0],
      attack: 14,
      speed: 1.5,
      melee: 5,
      pierce: 7,
      range: 0,
      task:
        kind === "Villager" ? "Gathering" : index === 1 ? "Idle" : "Attacking",
      resource: ["food", "wood", "gold"][index % 3],
    }));
    if (state.startsWith("enemy"))
      Object.assign(selected[0], {
        player: 1,
        attack: 0,
        baseAttack: 0,
        reload: 0,
        sight: 0,
        speed: 0,
        melee: 0,
        pierce: 0,
        bonuses: Array(7).fill(0),
      });
    roster = selected;
    const queue = {
      id: 41,
      kind: buildingKinds.indexOf("Stable"),
      elapsed: 10,
      total: 30,
      entries: [1, 2, 3].map((id) => [
        id,
        0,
        trainingKinds.indexOf("CamelRider"),
        30,
      ]),
    };
    if (state === "blocked" || state === "short") {
      const blocked = state === "blocked";
      queue.kind = buildingKinds.indexOf(selected[0].kind);
      queue.elapsed = blocked ? 30 : 29;
      queue.entries = [
        [1, 0, trainingKinds.indexOf(blocked ? "Knight" : "Villager"), 30],
        [
          2,
          0,
          blocked
            ? trainingKinds.indexOf("CamelRider")
            : -1 - techKinds.indexOf("Loom"),
          30,
        ],
      ];
    }
    const trainingRows =
      state === "buildings"
        ? selected.map(({ id, kind }) => ({
            ...queue,
            kind: buildingKinds.indexOf(kind),
            id,
            entries: id === 41 ? queue.entries : [],
          }))
        : [];
    // Deliberately deliver A's stale queue when B becomes the selection.
    select({ selected, queue, trainingRows });
    const panel = new Float64Array(512);
    const first = selected[0];
    const site = buildingKinds.indexOf(first.kind);
    panel.set([2, site, first.hp, first.maxHp, 1000, -1]);
    if (first.kind === "Stable") {
      const start = 7 + techCodes + buildingCodes;
      const kinds = ["LightCavalry", "Knight", "CamelRider"];
      panel[start] = kinds.length;
      kinds.forEach((kind, cell) => {
        panel.set([trainingKinds.indexOf(kind), 1, cell], start + 1 + cell * 3);
      });
      panel[start + 1 + kinds.length * 3] = -1;
    }
    document.getElementById("scene").dataset.selectedStance =
      state === "unit" || state === "mixed" ? "0" : "";
    document.getElementById("idle-villager-count").textContent = "87";
    update(panel);
    if (state === "garrison") shelter([15, 0, 0, 0]);
    if (state === "governor")
      governor("Governor · 3 towns · Balanced", [25, 25, 25, 25], true);
    ranger(
      state === "ranger"
        ? "Ranger · Scouts 8/8 · 3 in sight, nearest at 210, 180 · sweeping around 200, 190 · held by the King"
        : "",
      true,
    );
  };
})();
