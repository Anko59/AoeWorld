export const ages = ['Dark Age', 'Feudal Age', 'Castle Age', 'Imperial Age'];

const unique = choices => choices.length === 1 ? choices[0] : undefined;

function linkedParent(node, candidates) {
  const older = candidates.filter(parent => parent.key !== node.key && parent.age <= node.age);
  const exact = older.filter(parent => parent.node_type === node.link_kind);
  const atSite = parent => parent.site === node.site;
  const exactHere = exact.filter(atSite);
  if (exactHere.length) return unique(exactHere);
  if (node.kind === 'building' && exact.length) return unique(exact);
  // DE also uses Research links for upgrades to non-tech structures at that site.
  if (node.kind === 'tech' && node.link_kind === 'Research') {
    return unique(older.filter(parent => atSite(parent) && parent.node_type === 'BuildingNonTech'));
  }
  // Some DE entries describe a research or a non-tech structure as BuildingTech.
  // Require the same site for research. Units and research share numeric IDs.
  if (node.link_kind === 'BuildingTech') {
    return unique(older.filter(parent => parent.kind === 'building' &&
      (atSite(parent) || node.kind === 'building')))
      ?? unique(older.filter(parent => parent.kind === 'tech' &&
        node.kind === 'tech' && atSite(parent)));
  }
  if (node.link_kind === 'BuildingNonTech' && node.kind === 'building') {
    return unique(older.filter(parent => parent.kind === 'building'));
  }
}

function rowSite(node, facilities, parents) {
  let site = facilities.get(node.site);
  const seen = new Set();
  while (site && !seen.has(site.key)) {
    const parent = parents.get(site.key);
    if (site.node_type !== 'BuildingNonTech' || parent?.node_type !== 'BuildingNonTech') break;
    seen.add(site.key);
    site = facilities.get(parent.site);
  }
  return site;
}

export function treeModel(nodes, { kind, showUnavailable, query }) {
  const entries = nodes.map((node, key) => ({
    ...node, key,
    age: Math.max(1, Math.min(ages.length, Number(node.age) || 1)),
    site: node.building ?? (node.kind === 'building' ? node.id : null),
  }));
  const facilities = new Map(
    entries.filter(node => node.kind === 'building').map(node => [node.id, node]),
  );
  const byId = new Map();
  for (const node of entries) {
    if (!byId.has(node.id)) byId.set(node.id, []);
    byId.get(node.id).push(node);
  }
  const parents = new Map();
  for (const node of entries) {
    const parent = linkedParent(node, byId.get(node.link) ?? []);
    if (parent) parents.set(node.key, parent);
  }
  const visible = entries.filter(node =>
    (showUnavailable || node.available) && (!kind || node.kind === kind)
      && node.name.toLocaleLowerCase().includes(query));
  const rows = new Map(), links = [];
  const visibleKeys = new Set(visible.map(node => node.key));
  for (const node of visible) {
    const site = rowSite(node, facilities, parents);
    const location = site?.id ?? null;
    if (!rows.has(location)) rows.set(location, { site, columns: ages.map(() => []) });
    rows.get(location).columns[node.age - 1].push(node);
    const parent = parents.get(node.key);
    if (parent) {
      node.linkedFrom = parent.name;
      if (visibleKeys.has(parent.key)) links.push({ parent, child: node });
    }
  }
  return {
    rows: [...facilities.keys(), null].flatMap(id => rows.has(id) ? [rows.get(id)] : []),
    links,
  };
}
