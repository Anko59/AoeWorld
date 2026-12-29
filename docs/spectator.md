# Watching games

A spectator holds no seat and can give no orders. No realm is the watcher's own:
all are coloured and tinted alike and named, none is "you", the top bar
shows no stock, and one thing is selected at a time. Films are watched games. In a live game with a human
seat, the admin’s fog-free map runs the area shown at unit zoom in full detail.
This can change how units move and work. No player gains sight. Switching to
a player’s view, zooming out, moving away or disconnecting releases the area
after the usual short grace period. In an AI-only game a spectator's close camera
also wakes its admitted view. A film continues a kept save in a separate
arena. Replaying a recording always uses its recorded camera inputs.

Anybody may watch a match nobody plays: AIs among themselves, or a recorded
game. *Watch Game* on the main menu opens it, `/?play=1&spectate=1`. Where a
person plays, only the holder of the server's admin secret watches, by the
[admin panel](admin.md#the-admin-panel): any other page is refused, since a
player would see the others that way.

*Quit to Main Menu* leaves again and the match goes on; *Back to my game* goes
to the seat this browser holds. The panel lists every player with score, age,
people, army and stock (food, wood, gold, stone). A reload shows the whole map
again. Click a name to see that player's own view, or *See the whole map* to see
everything again. *Follow* keeps the camera on a player's largest army, the list
of armies on any one of them, *Follow the biggest fight* on the place with the
most fighters; moving the camera by hand stops it. While one player's view is
on, following an army or a fight changes to the view of a player who sees it.

The clock belongs to the person of the match and to the holder of the admin
secret. In a match without a person every spectator can pause it and change its
speed.

## Recorded games

A recording is one folder: a save of the world before its first tick, and
`orders.jsonl` with the orders each tick applied, in their order. Playing the
orders on the save gives the same game again. A hash of the world every 600
ticks proves it, and the panel says so when a server plays something else. A
recording plays only on the simulation revision that made it, which its first
line names.

- Record a game between AIs: `make ai-games AI_GAMES_ARGS="--games 1 --record
  <new folder> …"`, on a real map with `--source-package` and `--cut`. In Rust:
  `HeadlessMatch::start_recorded(plan, candidates, cut, civilisations, to)`,
  then `finish_recording`. The save keeps the civilisations of `--civilisations`,
  so a watcher needs no catalogue. A match a person starts in the browser is not recorded yet.
- Watch: start the server with `AOE_WATCH_GAME=<folder>` and
  `AOE_MAP_PACKAGE_DIRECTORY` holding the game's map, then open the address
  above. The game may still be running: the server follows the file.
- Saves in its middle: `--save-every 3000 --save-to <the recording's folder>` also
  saves the game every five minutes, as ordinary saves named by their tick
  (`…-t3000.save`). They change nothing in the game.
- Notes of the whole map: `--note-every 100` with `--save-to` writes what a
  spectator far out sees into `map.notes`. `POST /spectate/seek` with `{"tick":
  9000, "noted": true}` shows every page that note while the game stands still: a
  film of the map needs no second play. The pages stay at the note, wherever
  their cameras go, until the game goes on. They connect again before the first
  note, before an earlier one and when the game goes on. A note does not hold
  how much wood or gold is left: the forests and mines shown are those of the
  moment at which the game stands.
- Move through it: *Go there* runs forward to a minute as fast as the server
  can. Going back starts again from the save.
- Soon near a minute: `POST /spectate/seek` with `{"tick": 9000, "saved": true}`
  goes on from the last save before that tick. Every unit has its place and its
  job there, but a save does not hold the middle of a step, so from then on the
  game is only nearly the recorded one: a fight can end otherwise. The panel says
  so, and `recorded.from_save` in `GET /spectate`.

## Films

`make film` serves a recording, runs it to the first minute and films the real
client while the game goes on:

```sh
make film FILM_GAME=<folder> FILM_FROM=95 FILM_TO=110 FILM_TITLE="The siege of Kyoto" \
  AOE_ASSET_PACK=local-assets/packs/<pack> AOE_MAP_PACKAGE_DIRECTORY=<folder of the map>
```

`FILM_FROM` and `FILM_TO` are game minutes; the game runs as fast as it must to
fit `FILM_SECONDS` (60). `FILM_CAMERA` is `fights` (the default: the camera
stays on the biggest fight while it lasts) or a path `minute,x,y;minute,x,y`
in tiles. The film goes to `SHOWCASE_OUT` (`.cache/showcase/showcase.webm`).
Films stay outside Git: attach them to an issue or a pull request.
