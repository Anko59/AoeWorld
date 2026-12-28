# Trade and the Wonder

Sources: DE DAT via aoe2techtree `data.json` (update 188329) for costs, hit
points, speeds and times; the gold formula from the openage reverse-engineering
notes (`reverse_engineering/game_mechanics/market.md`, The Conquerors) and the
AoE2 DE forum thread "An accurate formula for trade" for the work rates. Not
verified in the current client; check an in-game route before relying on the
Cog rate.

## Trade Cart and Trade Cog

- Trade Cart (DAT 128): Market, Feudal Age, 100 wood and 50 gold, 51 s, 70 hp,
  0/0 armour, speed 1.25, LOS 7. Trade Cog (DAT 17): Dock, Feudal Age, 100 wood
  and 50 gold, 36 s, 80 hp, 0/6 armour, speed 1.65, LOS 6.
- A trained trader starts a run by itself: it walks or sails between its home
  building and the farthest complete building of the same kind that belongs to a
  realm it may trade with, and is paid on arrival at each end. Two buildings of
  one realm are no route (the owner's rule, 2026-12-26). `trades_with` in
  `economy/trade/mod.rs` allows trade with allies and realms under an active truce.
- The pay at both ends is ours: DE pays a trader only when it is home again,
  and it too trades only with other players.
- A partner it cannot reach is passed over for the next. With no partner, or
  after the last own building fell, it waits and looks again every two seconds.
  A destroyed or unfinished partner is replaced, and a run whose two ends come
  to belong to one realm ends without pay.
- The owner reads that a friend's Market (Dock) is needed: on the training
  button, on the card of a trader that stands without a load, and once in the
  chronicle when a trader has to wait (`economy/trade/waiting.rs`).
- Gold per leg: `2 * w * (d / size + 0.3) * d + 0.5`, floored, where
  `d = sqrt(max(0, dx - 5)^2 + max(0, dy - 5)^2)` is the centre distance in
  tiles, `size` the shorter map edge and `w` 0.23 (Cart) or 0.299 (Cog). Centres
  closer than 12 tiles are not a route. A run first walks to the named
  building (no pay) and is paid only for a leg it departed and then finished.
- Any manual order (move, attack, stop, delete) ends the run. `TradeOrder`
  (right-click an own Market or Dock with traders selected; Python
  `client.trade(unit, building)`) starts it again from that building, and
  `AlliedTradeOrder` (right-click a friend's) from the nearest own one to it.
- A save keeps each run with its load, and a trader without a run stands still
  after a load (`trade/saved.rs`). A save older than snapshot 89 names no runs:
  its conversion (`make save-upgrade`) starts every trader again from an own building.
- Caravan makes Trade Carts and Trade Cogs move 20% faster (DE help text: "Trade Units move +20% faster"),
  through the technology speed rows (`TechTarget::Trade` in `research/generic_effects.rs`).

## Wonder (the Palace)

DAT 276, shown as the Palace: Castle Age, 1000 wood, 1000 stone, 1000 gold, 3500 s for one builder,
4800 hp, 5x5, armour 3 melee / 10 pierce, LOS 8. It is not a victory monument: no Wonder
victory exists. It trains the six council seats (1000 gold each, one of each role per player)
and holds them inside; when it falls they die (`docs/hierarchy/spec.md`).
