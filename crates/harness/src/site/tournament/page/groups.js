// Families (how strong, since when, who descends from whom) and the coding
// agents compared.
import { dotRows, timeChart } from './charts.js';
import { compact, empty, h, known, number, plural, seconds, section, share, signed, table, when } from './dom.js';
import { regraded, stateName } from './ranking.js';
import { aiLink, colour, legend, shield } from './shields.js';

/** The families drawn in their colours; more lines than this hide each other. */
const LEADING = 8;
/** Under this many AIs an agent's figures are mostly luck. */
const ENOUGH = 5;

/** Children under their first parent, strongest line first. */
function lineage(data) {
  const children = new Map();
  const roots = [];
  for (const ai of data.ais) {
    const parent = ai.parents.find((id) => data.byId.has(id) && id !== ai.id);
    if (parent) children.set(parent, [...(children.get(parent) ?? []), ai]);
    else roots.push(ai);
  }
  const drawn = new Set();
  let deepest = 1;
  const branch = (ai, depth) => {
    if (drawn.has(ai.id)) return null;
    drawn.add(ai.id);
    deepest = Math.max(deepest, depth);
    const others = ai.parents.slice(1).map((id) => data.byId.get(id)?.name ?? id);
    const kids = children.get(ai.id) ?? [];
    return h(
      'li',
      {},
      h(
        'div',
        { class: 'kin' },
        aiLink(ai),
        h('b', {}, known(ai.rating) ? number(ai.rating) : ''),
        h('small', {}, [stateName(ai), others.length && `also from ${others.join(', ')}`].filter(Boolean).join(' · ')),
      ),
      kids.length > 0 && h('ul', {}, kids.map((kid) => branch(kid, depth + 1))),
    );
  };
  const trees = roots.map((ai) => branch(ai, 0));
  // The deeper the descent, the smaller its steps, so that the last name still has room.
  return h('ul', { class: 'tree', style: `--deepest: ${deepest}` }, trees);
}

export function familiesView(data) {
  const { families } = data;
  if (!families.length) return { title: 'Families', nodes: [empty('No family yet.')] };
  const ranked = [...families].sort((a, b) => (b.best ?? -Infinity) - (a.best ?? -Infinity));
  const lines = ranked
    .filter((family) => family.curve.length)
    .map(({ name, curve }, i) => ({ name, family: name, colour: colour(name), points: curve, quiet: i >= LEADING, label: i < LEADING ? name : null }));
  const leading = lines.filter((line) => !line.quiet).map((line) => line.name);
  const columns = [
    { title: 'Family', as: 'who', cell: (family) => h('span', { class: 'ai' }, shield(family.name), h('span', {}, family.name)) },
    { title: 'Best', n: true, as: 'rating', cell: (family) => h('b', {}, number(family.best)) },
    { title: 'Best AI', as: 'fact', cell: (family) => (family.best_ai ? aiLink(data.byId.get(family.best_ai), family.best_ai) : '–') },
    { title: 'Typical', n: true, as: 'fact', note: 'Median rating', cell: (family) => number(family.typical) },
    { title: 'Written', n: true, as: 'fact', cell: (family) => number(family.written) },
    { title: 'Still playing', n: true, as: 'fact', cell: (family) => number(family.alive) },
    { title: 'First seen', n: true, as: 'fact', cell: (family) => when(seconds(family.first_seen)) },
  ];
  return {
    title: 'Families',
    nodes: [
      section(
        'How strong each family has become',
        `The best rating in each family at each moment. An AI counts from its ${data.settled_games}th game.${lines.length > LEADING ? ` The ${LEADING} strongest are in colour with their arms, the others grey.` : ''}`,
        lines.length ? [legend(leading), timeChart('Best rating of each family over time', lines, { mark: regraded(data) })] : empty('No family has a settled rating yet.'),
      ),
      section('Families', 'A family is a style of play; its coat of arms stands beside each of its AIs.', table(columns, ranked)),
      section('Who descends from whom', 'An AI stands under the one it was rewritten from.', lineage(data)),
    ],
  };
}

export function agentsView(data) {
  const { agents } = data;
  if (!agents.length) return { title: 'Coding agents', nodes: [empty('No coding agent has finished an AI yet.')] };
  const columns = [
    {
      title: 'Coding agent',
      as: 'who',
      cell: (agent) => [h('b', {}, agent.name), agent.rated < ENOUGH && h('small', {}, h('em', {}, 'too few rated AIs to judge'))],
    },
    { title: 'Typical', n: true, as: 'rating', note: 'Median rating of its AIs', cell: (agent) => h('b', {}, number(agent.typical)) },
    { title: 'Best', n: true, as: 'fact', cell: (agent) => number(agent.best) },
    {
      title: 'Gain on parent',
      n: true,
      as: 'fact',
      note: 'Median rating points over the AI it started from',
      cell: (agent) => (agent.gain_of ? signed(agent.gain) : '–'),
    },
    { title: 'Written', n: true, as: 'fact', cell: (agent) => number(agent.written) },
    { title: 'Did not work', n: true, as: 'fact', note: 'It failed to build, crashed, or copied another AI before it played', cell: (agent) => number(agent.unplayable) },
    { title: 'Still playing', n: true, as: 'fact', cell: (agent) => `${number(agent.alive)} (${share(agent.alive, agent.written)})` },
    {
      title: 'Tokens per AI',
      n: true,
      as: 'fact',
      cell: (agent) => (agent.tokens_of ? compact(agent.tokens / agent.tokens_of) : '–'),
    },
    { title: 'Tokens', n: true, as: 'fact', cell: (agent) => compact(agent.tokens) },
  ];
  const rated = agents.filter((agent) => agent.ratings.length);
  const rows = rated.map((agent) => ({
    name: `${agent.name} · ${plural(agent.rated, 'rated AI')}`,
    middle: agent.typical,
    dots: agent.ratings.map(([id, value]) => ({
      value,
      name: data.byId.get(id)?.name ?? id,
      href: `#/ai/${encodeURIComponent(id)}`,
      colour: 'var(--series-1)',
    })),
  }));
  return {
    title: 'Coding agents',
    nodes: [
      section(
        'Which coding agent writes the strongest AIs',
        `Each dot is one AI, the upright line the typical one. An AI counts from its ${data.settled_games}th game.`,
        rows.length ? dotRows('Ratings of the AIs each coding agent wrote', rows) : empty('None of their AIs has a settled rating yet.'),
      ),
      section(
        'Compared',
        'The best AI favours whoever wrote the most, so agents are ordered by their typical one. The gain on the parent is the fairest single figure: it does not reward an agent for being given a strong AI to start from.',
        table(columns, agents, 'agents'),
      ),
    ],
  };
}
