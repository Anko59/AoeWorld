# Watching games

A spectator holds no seat. It can give no order, and its camera changes nothing
in the match: no other player, AI or simulation result notices it.

Open `/?play=1&spectate=1` on the server of the match (or *Watch in a second
window* in the game menu). The panel lists every player with score, age, people,
army and stock. Click a name to see that player's own view, or *See the whole
map* in the game menu to see everything again. *Follow* keeps the camera on a
player's largest army, *Follow the biggest fight* on the place with the most
fighters; moving the camera by hand stops it.

Anybody may watch a match with at most one person. A match between several
people cannot be watched: one of them could look at the others that way.

The clock belongs to the person of the match. In a match without one (AIs among
themselves, a recorded game) every spectator can pause it and change its speed.

## Recorded games

A recording is one folder: a save of the world before its first tick, and
`orders.jsonl` with the orders each tick applied, in their order. Playing the
orders on the save gives the same game again. A hash of the world every 600
ticks proves it, and the panel says so when a server plays something else. A
recording plays only on the simulation revision that made it, which its first
line names.

- Record: `HeadlessMatch::start_recorded(plan, candidates, cut, to)`, or
  `GameplayService::recorded` for a match started another way, before its seats
  join. `finish_recording` writes the end.
- Watch: start the server with `AOE_WATCH_GAME=<folder>` and
  `AOE_MAP_PACKAGE_DIRECTORY` holding the game's map, then open the address
  above. The game may still be running: the server follows the file.
- Move through it: *Go there* runs forward to a minute as fast as the server
  can. Going back starts again from the save.
