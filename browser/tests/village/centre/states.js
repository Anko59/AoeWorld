/* global window, document */
(async () => {
  const { buildingKinds, names, trainingKinds } =
    await import("/interface/menu/catalog.js");
  const buildings = window.aoeBuildings;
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
      hp: 118,
      maxHp: 160,
      attack: 14,
      speed: 1.5,
      melee: 5,
      pierce: 7,
      range: 0,
      task: kind === "Villager" ? "Gathering" : "Moving",
      resource: ["food", "wood", "gold"][index % 3],
    }));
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
    panel.set([2, buildingKinds.indexOf(selected[0].kind), 118, 160, 1000, -1]);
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
