import { updateButtonTooltip } from '/interface/controls/tooltip.js';
import { icon } from '/interface/ui-art.js';
import { buildingKind, names, price } from '/interface/menu/catalog.js';
import { iconGrid } from './grid.js';

// Research from the far view. Rust reports, for every technology, an availability
// code and the owned building that would research it; this panel only shows it.
const reasons = ['', 'Ready', 'Feudal Age', 'Done', 'Already queued', 'Food', 'Wood', 'Gold', 'Stone', 'Queue full', 'Building', 'Needs buildings', '', 'Castle Age', '', 'Imperial Age', 'No enemy King qualifies'];
export function initResearch(host) {
  const root = document.createElement('div');
  root.innerHTML = '<p class="far-hint" data-empty>Research becomes available here as soon as you own the building that teaches it.</p><p class="far-status" role="status"></p>';
  host.append(root);
  const status = root.querySelector('[role=status]'), empty = root.querySelector('[data-empty]');
  let groups = [], report = [], source = null, shape = '', current = new Map();
  const siteName = site => names[buildingKind(site)] ?? 'Building';
  // The list is replaced whenever the seat's rules or prices change. The grids
  // are rebuilt only when what they show changes; notes follow every report.
  function build() {
    const techs = window.aoeBuildings?.techs;
    if (!techs?.length || techs === source) return;
    source = techs;
    current = new Map(techs.map(t => [t.index, t]));
    const next = JSON.stringify(techs.map(t => [t.index, siteName(t.site), t.name, t.art]));
    if (next === shape) return;
    shape = next;
    for (const g of groups) { g.title.remove(); g.grid.grid.remove(); }
    groups = [];
    const sites = [...new Set(techs.map(t => t.site))].sort((a, b) => a - b);
    for (const site of sites) {
      const name = siteName(site);
      const title = document.createElement('div'); title.className = 'far-group'; title.textContent = name;
      const members = techs.filter(t => t.site === site).map(t => t.index);
      const grid = iconGrid(`${name} research`, members.map(index => {
        const t = current.get(index);
        return { id: index, label: t.name, art: icon('technologies', t.art, 'technology') };
      }), index => {
        const bid = report[4 + index * 2 + 1];
        if (bid >= 0) {
          window.aoeBuildings?.command(12, index, bid);
          status.textContent = `Ordered ${current.get(index).name} at ${name} #${bid}.`;
        }
      });
      root.insertBefore(title, status); root.insertBefore(grid.grid, status);
      groups.push({ title, grid, members });
    }
  }
  return {
    update(values) {
      report = Array.from(values); build();
      if (!groups.length) return;
      let any = false;
      for (const g of groups) {
        let shown = 0;
        for (const index of g.members) {
          const t = current.get(index);
          const code = report[4 + index * 2], at = report[4 + index * 2 + 1];
          const visible = Number.isFinite(code) && at >= 0 && code !== 0 && code !== 3;
          g.grid.set(index, { hidden: !visible, enabled: code === 1, note: visible ? (code === 1 ? t.label.split(' · ').slice(1).join(' · ').replace(/ (food|wood|gold|stone)/g, m => m[1].toUpperCase()) : reasons[code] ?? '') : '' });
          const reason = code === 1 ? '' : reasons[code];
          const terms = [price(t.cost), t.seconds + ' s'];
          updateButtonTooltip(g.grid.get(index), [t.name, ...(t.intel ? [t.intel] : [t.tooltip, ...terms]), reason].filter(Boolean).join(' · '));
          if (visible) shown++;
        }
        g.title.hidden = g.grid.grid.hidden = shown === 0; any ||= shown > 0;
      }
      empty.hidden = any;
    },
  };
}
