/* global window, document */
(async () => {
  const { buildingKinds, names, trainingKinds, techKinds, buildableKinds } =
    await import("/interface/menu/catalog.js");
  const buildings = window.aoeBuildings;
  const catalog = new Float64Array(4000);
  const unitStart = buildingKinds.length * 12 + techKinds.length * 5;
  for (const kind of ["Militia", "Archer", "Knight", "Paladin"]) {
    catalog.set(
      [1, 1, 60, 0, 75, 0],
      unitStart + trainingKinds.indexOf(kind) * 6,
    );
  }
  catalog.set([0, 175, 0, 0], buildingKinds.indexOf("Stable") * 12 + 5);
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
          ids.includes(actor.id) && !buildingKinds.includes(actor.kind),
      )
      .map(({ id, kind }) => ({
        kind,
        kills: id === 41 ? 6 : 0,
        razes: id === 41 ? 1 : 0,
        dealt_quarters: id === 41 ? 4856 : 4,
        taken_quarters: 1680,
        alive_ticks: 4000,
        kills_by: id === 41 ? { Militia: 3, Archer: 2, Knight: 1 } : {},
      }));
    return window.Promise.resolve(
      window.Response.json({ records, deaths: [] }),
    );
  };
  const select = buildings.selection.bind(buildings);
  const update = buildings.update.bind(buildings);
  const ranger = window.aoeRanger.update.bind(window.aoeRanger);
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
    unit: ["Paladin"],
    mixed: ["Militia", "Archer", "Militia", "Knight"],
    training: ["Stable"],
    building: ["Stable"],
    buildings: ["Stable", "Barracks", "Stable"],
    ranger: ["Ranger"],
    villagers: Array(6).fill("Villager"),
  };
  window.showCentre = (state) => {
    const selected = kinds[state].map((kind, index) => ({
      id: state === "building" ? 42 : 41 + index,
      kind,
      name: names[kind],
      owned: true,
      player: 0,
      colour: 0,
      hp: buildingKinds.includes(kind) ? 1400 : 118,
      maxHp: buildingKinds.includes(kind) ? 1500 : 160,
      tickHz: 10,
      baseAttack: 10,
      reload: 1.9,
      sight: 5,
      bonuses: [0, 5, 0, 0, 0, 0],
      attack: 14,
      speed: 1.5,
      melee: 5,
      pierce: 7,
      range: 0,
      task:
        kind === "Villager" ? "Gathering" : index === 1 ? "Idle" : "Attacking",
      resource: ["food", "wood", "gold"][index % 3],
    }));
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
      const start = 7 + techKinds.length + buildableKinds.length;
      for (const kind of ["LightCavalry", "Knight", "CamelRider"])
        panel[start + trainingKinds.indexOf(kind)] = 1;
    }
    document.getElementById("scene").dataset.selectedStance =
      state === "unit" || state === "mixed" ? "0" : "";
    document.getElementById("idle-villager-count").textContent = "87";
    update(panel);
    ranger(
      state === "ranger"
        ? "Ranger · Scouts 8/8 · 3 in sight, nearest at 210, 180 · sweeping around 200, 190 · held by the King"
        : "",
      true,
    );
  };
})();
