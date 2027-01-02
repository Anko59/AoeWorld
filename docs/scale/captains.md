# Captains' trial

Run **Captains trial** manually on dev during a quiet hour. One Ubuntu runner checks
the [league allowance](../../ai/league/guest/lending/capacity.py) before building.
It takes the latest public AI middle stage and its map from the nightly cache and
refuses a game that is not marked as an AI game. Locally use `make captains-bench`
with the same cache layout. `CAPTAINS_ARGS="--starts 1 --kind open"` plays one kind.

The program is `crates/contest`. The scenes are data in
[`scenes.json`](../../crates/contest/src/captains/scenes.json): a new kind is a new
entry there, played by the same clock and judged by the same rules as all others.

## What plays

Today is the shipped Captain, `TodaysCaptain`. Another `CaptainMind` competes once it
is listed in `CANDIDATES` in `crates/contest/src/captains/mod.rs`. Idle is the mind
that gives no order and buys nobody. Its men still strike who comes near.

In the game today's march takes over after a mind has strayed from the player's march
for 60 turns. In the contest it never does for Idle and candidates: a mind that does
not march does not arrive.

**Duels** set two minds against each other. They change places and nothing else moves.
**Single scenes** let each mind play alone from both ends of the land, against a
computer player's army without a Captain or against nobody. That army strikes the
nearest enemy it sees each second, then the buildings in its way.

## The scenes

| Group | Kinds |
|---|---|
| In the field | Open ground, outnumbered, a narrow passage, a leader on foot with mounted men, an army without a Captain, the Captain falls |
| On the way | A short march, a long hard road, an ambush, a lure beside the road, a bridge under fire from boats, neutral land, a soldier with another order |
| Towns | An open town, one with walls and a Castle, an army away when its town is attacked, Captain against Captain at a town, an old report |
| Raising an army | Much money in every age, little money in every age, recruits during the campaign, the money runs out |

Land is cut afresh from the map of the nightly game: 48 × 24 tiles, or 96 × 48 for towns,
long roads and recruiting. Passages and long roads are at most five half tiles wide at
their narrowest, open ground at least ten. Woods and mines are untouched.

Each realm is one of that game: its soldiers in the mix it had, its age and its
civilisation, and so its type of Captain. Where the game names no civilisation one is
drawn. A stored game holds the age but no technologies. A realm therefore knows all its
civilisation can learn in the ages before its own. `worth` is the price of the soldiers,
so equal sides have equal prices and not equal numbers.

Without `local-assets/civilisations.json` every realm plays the general civilisation.
The results say so, and such a run is no basis for a choice.

## Points

Each fight gives each mind 0 to 100 points:

* **50** for the goal: stand there with no enemy near, bring nine of ten men there,
  take the town by occupation or razing, or keep one's own.
* **20** for how near it came: the share of the men who are there, or of the town's health.
* **20** for the fight: the enemy's share of the losses, each side's loss counted as a
  share of its own price. On a march, the share of the army that is whole, once half have arrived.
* **10** for time and thrift, only with the goal.

The result stands per kind of scene and the weakest kind counts. No total is given.
Losses are shares, so no price of the original game appears.

## The results

`.cache/captains/contest.json` is what the page reads, `results.md` the same as a table
and `games.json` every fight. Per kind and mind it gives the points, the points of
today's mind in the same circumstances, goals, losses, spending and on how many pieces
of land the mind did better or worse. `types` shows how each type of Captain does when
today's mind leads both sides. `version` rises when a field changes its meaning.

One piece of land is one observation, however often chance was drawn on it: each is
played with three draws. `chance` is a two-sided sign test over them. With 22 kinds a
single comparison needs about 0.002, so ten pieces of land that all agree. All land of one run comes
from one game. Repeat on other nights before choosing a mind.

## Computing cost

`make captains-cost` after a run writes `cost.json` and a second table, never mixed
into the points. Scenes marked `cost` are played again on
the first land under Callgrind, in second 16 and the seconds of an order. It gives all
instructions per living soldier and tick, and those in the Captains' own code and in
this crate. Both sides count together. Compare only against the same opponent.
