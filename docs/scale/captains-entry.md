# Enter a mind for the Captains

A mind is one file, `crates/contest/captains/<name>.rs`. Nothing else has to change: the
build lists the files of that directory. The name has a to z, 0 to 9 and `_`, at most 30.

## The file

[`example.rs`](../../crates/contest/src/captains/example.rs) is a whole mind. The first
line is `//! ` and one sentence of at most 160 letters, which the page shows. Then follow
`use crate::captain::*;` and a `pub struct Mind` that is `Debug`, `Default` and a
`CaptainMind`. The file has at most 500 lines.

`crate::captain` names all there is: the types of
[`mind.rs`](../../crates/simulation/src/game_world/economy/captain/mind.rs), which says what
each field means, the kinds of units and buildings, positions, and `TodaysCaptain`, the
mind the game ships with. A position counts 1,024 to a tile.

| Question | Asked | Answer |
|---|---|---|
| `command` | once a second for each Captain | A march of the whole army, orders to companies or to the Captain, companies to divide |
| `recruit` | for each idle production building | Units to try, best first |
| `watches_march` | with the view | Whether the view names enemies during the player's march |

The same view must give the same answer, so a mind keeps nothing between two calls. An
order to a dead or foreign company is ignored.

The build refuses a file that names another crate or module, a part of `std` other than
plain values and ordered collections, `unsafe`, `static`, `HashMap`, its own macros or
modules, raw texts or raw pointers. The message says which word. The rules are in
[`entry.rs`](../../crates/contest/src/entry.rs). Write one `use` for each module.

## Play it here

With the public map and stage in `.cache/benchmark` ([Captains' trial](captains.md)):

```sh
make captains-bench CAPTAINS_ARGS="--mind <name> --starts 2"
make captains-cost
```

`--kind open` plays one kind of scene; the names are in
[`scenes.json`](../../crates/contest/src/captains/scenes.json). The results are in
`.cache/captains/results.md`, every fight in `games.json`.

## Play it on GitHub

The file goes to `captains/` of [Anko59/AoeWorld-ais](https://github.com/Anko59/AoeWorld-ais).
A run of **Captains trial** with its name adds the results to the
[page](https://anko59.github.io/AoeWorld/captains.html).

## How it is judged

[Captains' trial](captains.md) lists the scenes and the points. Every kind of scene is
compared with today's Captain on the same land. Computing cost stands apart.
A mind leads when it is better in at least one kind and worse in none, with enough land
in every kind. Among several such minds the one whose weakest kind has the largest lead is first.
