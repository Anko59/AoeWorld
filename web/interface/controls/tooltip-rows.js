// Structured tooltip rows (#2013): `data-tooltip-cost="food:60,gold:75,time:30"`
// and `data-tooltip-stats="hp:100,damage:10,armor:2/2,movementSpeed:1.35"`.
// Each item is an icon (the `--ui-stat-*` variable, if the pack set it) and a
// value. Plain-text tooltips never reach this module.
const COST = { time: 'reloadTime' };
const STAT_ICON = { time: 'reloadTime' };

function item(key, value, label) {
  const node = document.createElement('span');
  node.className = 'tt-item';
  node.title = label;
  const icon = document.createElement('i');
  icon.className = 'tt-icon';
  icon.dataset.stat = key;
  icon.style.setProperty('--tt-icon', `var(--ui-stat-${key})`);
  const number = document.createElement('b');
  number.textContent = value;
  node.append(icon, number);
  return node;
}

function parse(text) {
  return (text ?? '').split(',').map(part => part.split(':')).filter(([key, value]) => key && value);
}

// Armour pairs are `melee/pierce`.
function statItems(text) {
  return parse(text).flatMap(([key, value]) => {
    if (key === 'armor' && value.includes('/')) {
      const [melee, pierce] = value.split('/');
      return [item('armor', melee, 'melee armour'), item('range-armor', pierce, 'pierce armour')];
    }
    return [item(STAT_ICON[key] ?? key, value, key)];
  });
}

export function renderTooltip(tooltip, detail, cost, stats) {
  const segments = detail.split(/\n| · /).filter(part => !/^\d+ (food|wood|gold|stone)$/.test(part));
  const [title, ...rest] = segments;
  const heading = document.createElement('div');
  heading.className = 'tt-title';
  heading.textContent = title;
  const parts = [heading];
  const costs = parse(cost).map(([key, value]) => item(COST[key] ?? key, value, key));
  if (costs.length) {
    const row = document.createElement('div');
    row.className = 'tt-cost';
    row.append(...costs);
    parts.push(row);
  }
  if (rest.length) {
    const text = document.createElement('div');
    text.className = 'tt-text';
    text.textContent = rest.join('\n');
    parts.push(text);
  }
  const items = statItems(stats);
  if (items.length) {
    const row = document.createElement('div');
    row.className = 'tt-stats';
    row.append(...items);
    parts.push(row);
  }
  tooltip.replaceChildren(...parts);
}
