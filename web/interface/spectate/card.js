// A click on the live map without fog: whose is this? The realm's card of the
// admin panel answers, beside the map (docs/spectator.md).
const NEAR = 26;

/** The place of a tile on the page, as the far view draws it. */
export function placeOf([x, y], { center: [cx, cy], zoom, width, height }) {
  return [width / 2 + (x - cx - y + cy) * 64 * zoom, height / 2 + (x - cx + y - cy) * 32 * zoom];
}

/** What lies under `point`: a unit or building drawn there, else an army or a town of the far view. */
export function thingAt(point, actors, table, camera) {
  const nearest = things => things.map(thing => [Math.hypot(thing.at[0] - point[0], thing.at[1] - point[1]), thing])
    .filter(([away]) => away < NEAR).sort((a, b) => a[0] - b[0])[0]?.[1].is;
  const drawn = nearest(actors.filter(actor => actor.hp > 0 && actor.player >= 0).map(actor => ({ at: [actor.x, actor.y],
    is: { player: actor.player, kind: actor.kind === 'TownCenter' ? 'town' : 'unit', name: actor.kind } })));
  if (drawn) return drawn;
  const armies = table.armies.map(({ player, size, x, y }) => ({ at: placeOf([x, y], camera), is: { player, kind: 'army', size, x, y } }));
  const towns = table.players.flatMap(({ id, town_centers = [] }) => town_centers.map(({ x, y }) => ({ at: placeOf([x, y], camera), is: { player: id, kind: 'town', x, y } })));
  return nearest(armies) ?? nearest(towns);
}

/** `table()` is the last answer of `/spectate`. The displays are loaded at the first click that hits something. */
export function initCard(table) {
  // The client may put another canvas in the scene's place: look it up at each click.
  const onScene = event => event.target instanceof HTMLCanvasElement && event.target.id === 'scene';
  let from = null, card = null;
  const click = async event => {
    const start = from;
    from = null;
    if (!start || !table() || !onScene(event) || Math.hypot(event.clientX - start[0], event.clientY - start[1]) > 4) return;
    const scene = event.target, box = scene.getBoundingClientRect();
    const { cameraX, cameraY, zoom } = document.getElementById('minimap').dataset;
    const camera = { center: [Number(cameraX), Number(cameraY)], zoom: Number(zoom), width: box.width, height: box.height };
    const thing = thingAt([event.clientX - box.left, event.clientY - box.top], JSON.parse(scene.dataset.actors || '[]'), table(), camera);
    if (!thing) { card?.hide(); return; }
    if (!card) {
      const [{ mountCard }, { styles }] = await Promise.all([import('/admin/card.js'), import('./panel.js')]);
      styles();
      const root = document.createElement('div');
      document.getElementById('playground').append(root);
      card = mountCard(root);
    }
    card.show(thing).catch(() => card.hide());
  };
  document.addEventListener('pointerdown', event => { from = event.button === 0 && onScene(event) ? [event.clientX, event.clientY] : null; });
  document.addEventListener('pointerup', click);
}
