# What simplified play costs

Where nobody looks, the game plays towns, marches and battles with simpler rules
([game score](game-score.md) measures how fast, this page how truly).
`make fidelity` cuts moments out of real games, plays each watched, every unit in full, and unwatched,
and says what differs ([#2578](https://github.com/Anko59/AoeWorld/issues/2578)).

```bash
make fidelity FIDELITY_ARGS="--save path/to/<id>.save --package-directory path/to/map-packages --list"
make fidelity FIDELITY_ARGS="--stage .cache/benchmark/reference/stages/late.json --package-directory .cache/benchmark/reference/map --scenario f1"
```

| Id | Moment looked for | Judged by |
|---|---|---|
| `e1-20`, `e1-60`, `e1-200` | a town of 11 to 34, 35 to 109 or 110 to 400 villagers with a Steward and no enemy in sight, played for 30 minutes | food and wood a villager brings home a minute, villagers at the end |
| `e2` | a late town: the same with 35 villagers at least and a Farm for every other one | the same |
| `e3` | a town with 3 to 60 enemies in it who strike | villagers and raiders killed, how long an enemy stands in the town, food brought home |
| `e4` | a raid targets a working town, whose villagers flee to the Town Center and return to repair it | losses, shelter, work resumed, deliveries, health restored and who holds the town |
| `m1-100`, `m1-300`, `m1-1000`, `m1-2000` | 55 to 173, to 547, to 1,413 or to 5,000 men of one realm that stand together with the same goal 90 to 320 tiles away, and hardly an enemy between | when half and 95 of 100 have arrived, how many never do |
| `m2` | 55 men or more on such a way of which every one leads through a gap of at most about five tiles | when the first arrives and how long the others take, how many never do, whether they come in the order they stood |
| `f1-100`, `f1-300`, `f1-1000`, `f1-2000` | two armies that fight each other in the same square, as many men in the smaller one | who wins, the share of men each loses, how long men fall |
| `f3` | two mixed armies around a finished tower, with siege, ordered forward in lines and given two Monks per side | battle figures, recovered health, towers left, deliveries and who outnumbers the other near the tower |
| `b1` | a town with three walls, Towers or Castles at least and 30 enemies or more in it, of whom a tenth strikes | when the first of them falls, the share of buildings lost, the share of men each side loses |
| `b2` | a Castle with walls, gate, Town Center and relief column | losses, breach time, relief arrivals, deliveries and ground held |
| `b3` | three to five realms in a late AI game, with Kings, Governors and Stewards | town ownership, first capture, losses, deliveries and defeated realms |
| `n1` | two fleets that fight each other in the same square, 5 warships or more in the smaller one | who wins, the share of ships each loses, how long ships sink |
| `n2` | 5 soldiers of a realm or more aboard ships within 48 tiles of an enemy's building, with enemy soldiers, Towers or a Castle there; the runner orders the landing and the attack, the same both ways | men who step ashore and when, men each side loses |
| `n4` | two added transports off a defended shore | landing time, losses, deliveries and ground held |
| `n3` | a Dock with 3 fishing boats of its realm or more around it and no enemy warship, for 30 minutes | fish a boat brings in a minute, idle boats, boats at the end |
| `w1` | every realm of a nightly game from its early stage, played on by its computer player for `--whole-minutes` | whether the same realms become the larger ones, all four deliveries and stores, empty stores, soldiers and villagers lost, original towns held |
| `t1-town`, `t1-march`, `t1-battle` | the moments of `e1-60`, `m1-300` and `f1-300`, looked at every other minute instead of never | as there |

The sizes of a kind do not overlap, so a row for each shows whether a gap grows with the size.

## Where the moments come from

- `--save`: a saved game (current save format; `save-upgrade` converts an older one), read from the
  file without loading the whole world. A person's save stays on the machine: the file for the site
  gets figures only, never where anybody stood.
- `--stage`: a stage list of the [nightly benchmark game](benchmark-stages.md). A list has no orders,
  so the computer players play it on for `--minutes` first.
- `--whole`: a stage list for `w1`. Nothing is cut out of it: the whole game is played on, one game after
  the other on all cores, and each nudge gives the computer players another seed instead.
  The default is twenty minutes. At each minute end count realms with a completed Town Center
  and how many have zero food or zero wood. The percentages use all such realm-minutes.
  End stores sum the original participants' remaining goods. Control counts original Town Centers
  still standing under the same owner. Soldier and worker losses compare identities each second,
  including every member of a marching file. A birth and death within one second can be missed.

For `m2` the ground is read too: of all ways inside the place the widest is taken, and its narrowest spot
says whether there is a gap to pass. A search goes over everybody in the game and takes the marches nearest to the size asked for and the
battles where most men strike, no two on the same ground and none where a person owns anything. The place is cut out with everybody in it: their
orders, wounds, armies, managers, buildings, animals and felled trees (`WorldSnapshot::cut`). The map,
the realms' techs and their stores stay whole.

## An expedition from sea

Stage lists do not preserve loaded transports. For n4 use a fishing boat ten to 46 tiles
from a completed Town Center, Castle, Barracks or Mill with at least five defenders nearby.
Give a hostile realm two transports there with four Men-at-Arms, four Archers and four Knights
each in both runs. Follow the same orders as n2. Count the beachhead held when surviving
landed troops outnumber the original defenders within twelve tiles of the target.
Count all deliveries to the defending realm during the landing.

## A frontier between kingdoms

Only a late AI stage qualifies. The stage writer marks fresh AI games and preserves the
mark on restart. Save conversions and unknown sources are private, regardless of the stage name.
The exact bytes of the frozen England AI run 46920042827 are also recognized. Around a Town Center look within 80 or 144 tiles for three
to five realms with towns, no more than five realms present and at least twelve hostile soldiers
from other town-owning realms. Restore missing Kings, Governors where a province is available
and Stewards at one Town Center per realm, subject to room. Report the actual initial counts.
Order the hostile armies against the central town. Every second check which starting towns
have changed hands. Count each town once, including towns retaken, and report end ownership
separately. Time to first capture is conditional. Use the same stopping rule as b1.

## Relief of a Castle

Within 48 tiles of a Castle the defenders need a wall, gate, Town Center and at least four
front-line soldiers at least 24 tiles away. Thirty to five thousand enemies attack the nearest gate. A refused attack gets an approach order and a retry every five seconds.
Up to 32 outer defenders stop and get a call to return one minute in. Count survivors called
outside twelve tiles and those seen within twelve tiles after the call. The time to first arrival
is conditional on somebody making it. The defenders hold if they keep the Castle and none of
the original attackers remain within twelve tiles. As in b1 the attack can end before the call
if all attackers die.

## A town takes shelter

The town needs a Steward, at least three villagers at work outdoors and three to sixty raiders.
Both runs start after the same simulated blow removes a quarter of the Town Center’s remaining health.
The raiders get orders to attack it. The ten nearest working villagers, or all if fewer, get orders to
shelter there. A minute later they are released. Every ten seconds until accepted, a repair order
goes to up to two surviving workers. Restored health is the sum of positive one-second changes.
Carrying goods alone does not count as working. Among those seen inside, the delay to the first worker back at work is reported when one returns.
The share of runs in which any return counts failures too. A held town keeps its Town Center with
none of the original raiders within twelve tiles at the end of the thirty minutes.

## Mixed armies at a tower

The search keeps a 64 by 64 square around a Watch Tower, Guard Tower or Keep of one side.
The opponents must be at war. Each needs 24 or more foot, archers or horse of at least two classes.
At least one army has siege. The closest pair to 100 per side comes first.
The terrain, forces and buildings come from the game. The following intervention is repeated in both runs.
Each marching file counts every soldier and deploys before either run. Up to four front-line file heads or individual soldiers per side start at half their current health. Two extra Monks stand with each
line. Foot, archers and horse attack-move in line towards the opposing leader. Siege keeps its orders.
Recovered HP sums positive changes between one-second samples. Damage between samples can hide healing.
The side with more live foot, archers and horse in the 25 by 25 square around the tower site holds it.
A tie gives neither side the ground. Goods count all four resources delivered by villagers in the cut.

## How it is measured

- **Watched** means a person who owns nothing looks at the whole map with single units drawn;
  **unwatched** means the same person looks at nothing (in `t1`: looks a minute, then looks away for one).
  Everything else is the same start.
- Each moment is played `--nudges` times both ways. The first time it is exactly as it was, then
  everybody stands up to an eighth of a tile elsewhere: the engine repeats a start to the last number, so
  this is what makes chance visible.
- **Gap**: the unwatched mean against the watched mean.
- **Spread**: the standard deviation between watched runs of the *same* moment. Two moments differ for good
  reasons, so that difference is not counted as chance.
- **More than chance**: the gap is over two standard errors of the difference of the two means. With one run a
  moment nothing can be said, so nothing is.
- **Price**: instructions per unit and tick of the ticks alone. Each run is played on one thread with a map
  of its own, whose counter sees all the work; `--jobs` only sets how many runs go side by side. Without a
  hardware counter the table shows the time of a core instead.

It writes `fidelity.json` (what the site shows, [the site](../site.md)), `table.md`, which names the game, the
minute and the place of every moment, and `runs.json` (every run by itself, to fit a formula on) to
`.cache/fidelity`: after every finished moment, and after every pair of the whole games of `w1`, which come last. Whoever
stops it keeps what was played.

## Every night

The `fidelity` job of [`nightly.yml`](../../.github/workflows/nightly.yml) takes its moments on `dev` from two
games in turn: the frozen late stage of England, the same every night, and the middle and late stage of the
newest nightly game, another map each time, and plays that game on from its early stage for `w1`. Each start runs with three paired nudges, including the original. It leaves `fidelity.json` as the artifact `fidelity`, which the site reads. GitHub's
machines give no instruction counter, so the price in instructions is measured on our own machine only.

## Limits

- No computer player thinks while a moment is played (`w1` aside), so both ways follow the same orders; Generals and Stewards
  go on leading. A town is therefore led by its Steward alone.
- A cut keeps no orders of a fleet: the ships of `n1` go on with the target each had, and in `n2` every ship lands
  at the nearest shore to the goal on the water it floats on.
- The minutes before a stage list's moments are cut are played by the engine of that night, so even the frozen
  game's moments may shift when the rules change.
- A soldier who is inside a building when a battle (`f1`, `t1-battle`) ends counts as lost there.
- Nothing here is a limit yet: the table reports.
