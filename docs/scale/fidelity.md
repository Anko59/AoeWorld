# What simplified play costs

Where nobody looks, the game plays towns, marches and battles with simpler rules
([game score](game-score.md) measures how fast, this page how truly).
`make fidelity` cuts moments out of real games, plays each watched, every unit in full, and unwatched,
and says what differs ([#2578](https://github.com/Anko59/AoeWorld/issues/2578)).

```bash
make fidelity FIDELITY_ARGS="--save path/to/<id>.save --package-directory path/to/map-packages --list"
make fidelity FIDELITY_ARGS="--nightly .cache/benchmark/draws --package-directory .cache/benchmark/map --scenario battle"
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
| `f2-uphill` | a soldier targeting a higher enemy within 16 tiles | battle losses, participation and duration |
| `f2-reinforced` | call a nearby reserve into a fight | battle figures, share reaching it and time to first arrival |
| `f3-field` | a mixed army already supported by siege and Monks | battle figures, health recovered and Monks remaining |
| `f3` | two mixed armies around a finished tower, with siege, ordered forward in lines and given two Monks per side | battle figures, recovered health, towers left, deliveries and who outnumbers the other near the tower |
| `b1` | a town with three walls, Towers or Castles at least and 30 enemies or more in it, of whom a tenth strikes | when the first of them falls, the share of buildings lost, the share of men each side loses |
| `b2` | a Castle with walls, gate, Town Center and relief column | losses, breach time, relief arrivals, deliveries and ground held |
| `b3` | three to five realms in a late AI game, with Kings, Governors and Stewards | town ownership, first capture, losses, deliveries and defeated realms |
| `n1` | two fleets that fight each other in the same square, 5 warships or more in the smaller one | who wins, the share of ships each loses, how long ships sink |
| `n2` | 5 soldiers of a realm or more aboard ships within 48 tiles of an enemy's building, with enemy soldiers, Towers or a Castle there; the runner orders the landing and the attack, the same both ways | men who step ashore and when, men each side loses |
| `n4` | two added transports off a defended shore | landing time, losses, deliveries and ground held |
| `n3-trade` | a Trade Cog with a route between two realms’ working Docks | gold earned by sea in the cut, starting ships still afloat and time idle |
| `n3` | a Dock with 3 fishing boats of its realm or more around it and no enemy warship, for 30 minutes | fish a boat brings in a minute, idle boats, boats at the end |
| `w1` | every realm of a nightly game from a sampled start, played on by its computer player for `--whole-minutes` | whether the same realms become the larger ones, all four deliveries and stores, empty stores, soldiers and villagers lost, original towns held |
| `t1-town`, `t1-march`, `t1-battle` | the moments of `e1-60`, `m1-300` and `f1-300`, looked at every other minute instead of never | as there |

These are recipe identifiers for inspecting individual cases locally. Nightly history combines sizes and recipes by kind.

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
says whether there is a gap to pass. Local searches exclude places where a person owns anything. Nightly draws exclude overlapping places within each kind and snapshot. The place is cut out with everybody in it: their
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
Around a Town Center look within 80 or 144 tiles for three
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

## Field engagements and sea trade

Only public AI games qualify for the four new searches. Centre a 129-tile square
on the target of an attack between opposing soldiers at most 16 tiles apart.
Require at least four soldiers a side. Count every member of a marching file
and deploy them in both runs. Compare the same terrain levels as combat.
For reinforcement, take up to 32 foot, archers or horse without attack targets
24 to 56 tiles from contact, from the side with more eligible troops up to that
limit. Require at least four. Order them to attack-move to the target tile.
Count each arrival within twelve tiles once. Both searches use square distances.
For the mixed field battle one side must already have at least two of foot,
archers and horse, siege and a Monk. Measure positive one-second HP changes.

Keep both ends of a live sea route and the ships going either way, plus
sixteen tiles around them. Play for thirty minutes. Count all Cog earnings
in the cut, including other routes through it. Idle time and survival follow
only the starting ships of the selected route. Land trade never counts.

## Mixed armies at a tower

The search keeps a 64 by 64 square around a Watch Tower, Guard Tower or Keep of one side.
The opponents must be at war. Each needs 24 or more foot, archers or horse of at least two classes.
At least one army has siege. All eligible pairs enter the nightly draw.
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
- **More than chance** requires the gap to exceed two standard errors from the nudges and the draw band below. One nightly draw cannot establish that.
- **Price**: instructions per unit and tick of the ticks alone. Each run is played on one thread with a map
  of its own, whose counter sees all the work; `--jobs` only sets how many runs go side by side. Without a
  hardware counter the table shows the time of a core instead.

It writes `fidelity.json` (what the site shows, [the site](../site.md)), `table.md`, which names the game, the
minute and the place of every moment, and `runs.json` (every run by itself, to fit a formula on) to
`.cache/fidelity`: after every finished moment, and after every pair of the whole games of `w1`, which come last. Whoever
stops it keeps what was played.

## Every night

The completed 100-realm league game keeps its initial, hourly, end and battle
snapshots with the map in a private Actions cache named `night-scenes-…`.
The summary checks that every stage came from AI play and records the UTC date
from the first leg, the run number, ticks and save digests. The only human slot
in this game belongs to the scripted player. The nightly job restores the latest
complete cache. It never uses a fixed reference or an owner save.

If GitHub evicts the draw, the job rebuilds the same manifest from the completed
league leg and the matching map in the stage or film cache. Checkpoints, short
trials and stage lists alone cannot supply a draw. A pinned comparison only
accepts its requested run and attempt. Only an unpinned rebuild on dev writes
the cache back. When no complete source survives, the job warns in the run
summary and publishes no measurement. A broken manifest still fails validation.

After verifying each digest, the offline converter puts any supported older
snapshot in a temporary directory for the comparison. The cache stays unchanged.
For a specific league game, dispatch nightly validation with `scene_chain` set
to the run number and attempt joined by a dash. This plays the cuts alone
unless you select `compare_whole`. That repeats only the twenty-minute games at
the selected revision and its first parent. Check the draw fingerprints match.
The parent report stays in the `fidelity-parent` artifact, outside Pages.
Only results from dev enter the site. Starts count distinct cuts, runs include
their repeated nudges.

A seed from the UTC day and run number shuffles eligible places. Draw up to three
per kind (six on cuts-only dispatches) across snapshot times, sizes, recipes, realms, recorded civilisations
and regions. At each step prefer the most new categories, with ties in shuffled
order. A missing civilisation catalogue contributes no known profiles.
The sample deliberately covers different situations. It does not estimate
how often each situation occurs in normal play. A night without a qualifying
landing, for instance, contributes no landing estimate. Intermittent viewing
remains a separate local experiment.

For whole games, select up to three different snapshots without replacement.
Run the ordinary AI players for two minutes in each mode, twice with paired
seeds. The `whole-2m` history measures the immediate effect of switching modes.
For longer-term divergence use `--scenario w1` with the twenty-minute default. These continuations measure
the economy from what the tournament left on the map. They do not replay
the tournament programs or preserve their pending orders.

`fidelity.json` reports each of town, raid, march, battle, siege, relief, landing,
fishing, uphill, reinforced, combined, trade and whole under a stable `id` and `kind`, with the source `night`.
A paired observation requires both values. For each measure, `draws` counts
distinct contributing starts. The approximate 95% `draw_band` is a half-width
in the measure's units around unwatched minus watched. Sum the deviations of
paired differences from their pooled mean inside each draw, square those sums
and add them. Multiply by draws divided by draws minus one, take the square
root, divide by the number of pairs and multiply by the two-sided Student
critical value for draws minus one degrees of freedom. Fewer than two draws
give null. The band describes variation within a night. Nearby battles and
successive snapshots can be related. This cannot measure variation across maps.
Only public examples include `ends.ground`, a row-major grid of terrain symbols
with 24 cells on the long side and the short side rounded up proportionally.

## Test one candidate

With the same cache and a trusted candidate release build of `aoe-harness`
inside the mounted checkout, run on the reference checkout

```bash
make fidelity FIDELITY_ARGS="--nightly .cache/benchmark/draws --package-directory .cache/benchmark/map --candidate .cache/candidate/aoe-harness --out .cache/challenge"
```

This tests a single proposal. It never edits parameters, installs a winner or
starts another climb. Split the source ticks randomly without replacement.
Only after a strict improvement on the trial half draw a new seed and test the
same two binaries on the reserved half. Check both executable digests and the
manifest before and after each run. Reject mismatched draw fingerprints.
Score main measures seen on two or more draws by absolute difference divided
by the sum of absolute means (zero for two zeros). Average within kind and
give each measured kind equal weight. Changed coverage or a tie cannot pass.
A positive reduction on both halves writes `accepted: true` in `verdict.json`.
Inspect both reports and their bands before treating an improvement as material.
This is a screening rule, not a significance test or a speed qualification.

## Limits

- No computer player thinks while a moment is played (`w1` aside), so both ways follow the same orders; Generals and Stewards
  go on leading. A town is therefore led by its Steward alone.
- A cut keeps no orders of a fleet: the ships of `n1` go on with the target each had, and in `n2` every ship lands
  at the nearest shore to the goal on the water it floats on.
- A soldier who is inside a building when a battle (`f1`, `t1-battle`) ends counts as lost there.
- Nothing here is a limit yet: the table reports.
