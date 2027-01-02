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

Today is the shipped Captain, `TodaysCaptain`. Every file in `crates/contest/captains/`
is another mind ([how to enter one](captains-entry.md)). Idle is the mind that gives no
order and buys nobody. Its men still strike who comes near. `--mind <name>` plays only
today's mind and that one.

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

Other processes play the games (`crates/contest/src/workers.rs`). A mind that never ends, or
fills the memory, ends only one of them. It is named in `results.md`, loses that kind of
scene and all after it, and is not counted by `captains-cost`. A Captain stopped while he
serves under the Generals gives no more orders, and the log names him. Each such mind ends at
most eight games of a kind, with any number of threads, before it is out of all of them.

One piece of land is one observation, however often chance was drawn on it: each is
played with three draws. `chance` is a two-sided sign test over them. A difference counts
below 0.05 shared among all kinds, 0.0023 with 22. That takes 10 pieces of land if all
agree, 14 if one in ten goes the other way and 27 if one in five does. All land of one run
comes from one game, so repeat on other nights before choosing a mind.

One mind against today's on 10 pieces of land is about 2,300 fights. On the development
laptop, one core, 2 pieces took 720 fights and 174 seconds with Idle beside it, so 10 for
one mind alone take about 9 minutes after the build. GitHub's time is not measured yet.

## The Generals

`--generals` plays the scenes of `crates/contest/src/generals/scenes.json` by the same
clock and points. They are listed in [generals.md](generals.md). Every General leads the same Captains, today's or the one `--captain`
names. Files in `crates/contest/generals/` enter as the Captains' do, with
`use crate::general::*;` and a `pub struct Mind` that is a `GeneralMind`. Each Captain
starts with his own men, and the player sends the General to the
rival's town, whose place he knows, and orders him to defeat the rival once it is in sight.
The fight ends when every rival's town is taken. A realm starts with food for the whole campaign:
76 men eat 1,000 in two minutes and then desert. What a conquered town yields counts
against what was spent. Each piece of land is played with one draw. The results are in
`.cache/captains/generals`.

## The public file

`CAPTAINS_ARGS="--ledger <file> --engine <revision> --date <day>"` plays nothing and adds
the last run, with its cost if counted, to the file the page reads. It refuses a run
without the civilisations.

Nights add up for each mind. The land of one night counts once, however often it is played.
A mind whose file changed starts again. When today's Captain, the scenes, the land or the
points change, all start again and the file keeps who led until then under `seasons`. The
build takes fingerprints of those sources, so a changed comment counts too. Other changes
to the game do not start a new count.

Each tournament has a file of its own in the same format, `captains.json` and
`generals.json`. No kind of scene is in both, so a run of the other one is refused. On
GitHub the Captain who leads serves under every General, with the very file he won with. When he changes, the Generals start
again.

`leader` is the mind that is better in at least one kind and worse in none, with the land
it needs in every kind, and the largest lead in its weakest kind. Without one, today's mind leads.

## The page

`crates/contest/page/` holds the page, which the site shows as `captains.html`. It reads
`captains.json`, the file the runs on GitHub add to: each run of **Captains trial** takes
the file of the last one, plays, and uploads it again as the artifact `captains-ledger`.
The site takes the newest one of dev and keeps it with its history, where a later run finds
it once GitHub has dropped the artifact. The trial writes nothing to the repository.
`captains.html?generals` reads `generals.json` instead.

Each scene has three pictures on the page: the start, the way there and the decision, which is
the fall of a town or the last fight for it, and elsewhere the fight that cost most. The
nightly film's job makes them with the original art after the film. `make contest-pictures`
plays today's mind once per scene, saves the three moments with the piece of land beside each,
and opens them in the real client. Only the finished pictures leave the job, as the artifact
`contest-pictures`. A scene keeps its pictures until its entry in `scenes.json` changes, or
`VERSION` in `crates/contest/src/arena/pictures/mod.rs`. One that fails is left out and tried
again the next night.

The run's input `minds` names files in `captains/` of
[Anko59/AoeWorld-ais](https://github.com/Anko59/AoeWorld-ais). They are checked and built,
then play in a container without the network that can write nothing but the results.
## Computing cost

`make captains-cost` after a run writes `cost.json` and a second table, never mixed
into the points. Scenes marked `cost` are played again on
the first land under Callgrind, in seconds 8 and 16 and the seconds of later orders. The
first order is left out, since the game then reads its land. It uses the build that played. It gives all instructions of the game per living soldier and tick, and
of these what the minds spent on their answers. The game's own work for a Captain, such as
looking around and carrying out his orders, is in the first number only. Both sides count
together. Compare only against the same opponent.
