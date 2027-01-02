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
| `command` | once a second for each Captain | A march of the whole army, orders to companies or to the Captain, companies to divide, their formations and stances |
| `recruit` | for each idle production building | Units to try, best first |
| `watches_march` | with the view | Whether the view names enemies during the player's march |

The same view must give the same answer, so a mind keeps nothing between two calls. An
order to a dead or foreign company is ignored. A company's formation is `Line`, `Box`,
`Staggered` or `Flank`, its stance `Aggressive`, `Defensive`, `StandGround` or `NoAttack`.
Nobody leaves a fight to take up a formation. Companies that march together use theirs only
when all have the same, else a line. A march keeps the formation it began with until all its
companies have the same other one; else each takes up its own on arrival. A mind whose code
panics, or whose numbers overflow, loses that game with 0 points. So does one whose answer
has more than 10,000 lines. A mind whose answer takes 20 seconds of processor time, calls
itself without end or needs more than 640 MB loses every game of that kind of scene and of
the kinds after it.

The build reads the syntax of the file and refuses all that is not listed in
[`entry.rs`](../../crates/contest/src/entry.rs). Allowed are `crate::captain`, the parts of
`std` with plain values and ordered collections, the usual derives and the macros `vec`,
`matches`, `format`, `write`, `assert` and `unreachable`. Refused are paths that start with
`::`, `unsafe`, `static`, `HashMap`, own macros or modules, raw names and raw pointers.
The message says what it met.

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
