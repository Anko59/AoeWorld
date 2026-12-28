// The deal orders and views as the flat numbers the WASM client takes and
// gives (crates/client/src/village/diplomacy/deals.rs).
const stanceNames = ['Enemy', 'Neutral', 'Ally'];
const actions = { Accept: 1, Refuse: 2, Withdraw: 3 };

export function encodeAction(action) {
  if (action === 'Seats') return [4];
  const [[name, value]] = Object.entries(action);
  if (name !== 'Offer') return [actions[name], value.offer];
  const { give, want, truce_seconds: truce, stance } = value;
  const sides = [give, want];
  return [
    0, truce, stanceNames.indexOf(stance),
    ...sides.flatMap(side => side.resources),
    ...sides.flatMap(side => [side.domains.length, side.provinces.length]),
    ...sides.flatMap(side => [...side.domains, ...side.provinces]),
  ];
}

export function decodeView(offers, seats, truces) {
  const view = { offers: [], truces: [] };
  let at = 0;
  const take = count => Array.from(offers.slice(at, (at += count)));
  while (at < offers.length) {
    const [id, from, to, seconds_left, truce_seconds, stance] = take(6);
    const giveResources = take(4), wantResources = take(4);
    const [giveDomains, giveProvinces, wantDomains, wantProvinces] = take(4);
    const give = { resources: giveResources, domains: take(giveDomains), provinces: take(giveProvinces) };
    const want = { resources: wantResources, domains: take(wantDomains), provinces: take(wantProvinces) };
    const terms = { give, want, truce_seconds, stance: stanceNames[stance] ?? null };
    view.offers.push({ id, from, to, seconds_left, terms });
  }
  if (seats.length) {
    const listed = [];
    const known = value => (value < 0 ? null : value);
    for (let i = 1; i + 5 < seats.length; i += 6) {
      const [id, x, y, governor, fromCapital, people] = seats.slice(i, i + 6);
      listed.push({ id, tile: { x, y }, governor: known(governor), fromCapital: known(fromCapital), people: known(people) });
    }
    view.seats_listed = { player: seats[0], seats: listed };
  }
  for (let i = 0; i + 1 < truces.length; i += 2) view.truces.push([truces[i], truces[i + 1]]);
  return view;
}
