# The AI league (#2316)

The aim is the best AI for the game: one that does well against many others at once on very large real maps,
with any civilisation and from any start, the poor ones too. Coding agents, the *mutators*, take the AIs there
are and make better ones; the league plays them, ranks them and keeps the best of each style. The mutators
work together: all code, results and lost games are open to all of them, and they share one notebook.

Nothing needs a person between `start` and `pause`. The code is `ai/league` (Python standard library), the games
are `make ai-games` with `--programs`, and everything it makes stays in one directory outside Git
(`AOE_LEAGUE_ROOT`). Why it is built this way: [ADR 0007](adr/0007-ai-evolution.md).

## Enter the tournament

[Results and games](https://anko59.github.io/AoeWorld/ai.html) are public.
Use the [guest kit](https://github.com/Anko59/AoeWorld-ais) on Linux or macOS.
Allow about 10 GB of disk and 6 GB of container memory. Start Docker
(Colima on a Mac), sign in with `gh` and follow the [setup](../README.md).

1. Work in the kit's `mine` directory. Write the AI in Rust and fill in its card.
2. Run `./tool check` from the kit root. When it reports **READY**, run
   `./tool play reference duel` and `./tool wait`. Inspect the result with
   `./tool query`. After edits, check and play again.
3. After a win against the reference AI, review your files. **Submission is public.**
   `./tool submit` opens a pull request from your fork with the checked AI and card.
   Only invited authors enter the league. Use `./tool status` to follow your entry.

## Lend a machine

Invited volunteers can play ranked games without submitting an AI.
Use a clean kit, a working GitHub fork, Python 3.9 or newer and Docker.
Allow about 4 GB of memory per core during builds. Run `./tool update`.
Check that your kit lists `worker` before starting. If it is missing, wait
for a kit release that includes lending.

`./tool worker --cores 2 --hours 4` runs up to two games at once for up to
four hours. Press Ctrl-C to stop early. The games run without network access.
The host publishes results and recordings on public `lend-` branches of
your fork. There is no pull request. The league counts each game once.
[Guest instructions](../ai/league/guest/README.md#lend-your-machine)

## Running it

Before installing a new engine, use authenticated `gh` access in the checkout to
[generate and review patch notes](../ai/league/worlds/daily.md#review-before-installation).
The installer requires a reviewed list for that revision. If compiled AIs belong
to another engine, use the daily controller’s `prepare` and `activate` steps
to switch the engine and rebuilt AIs together.

GitHub Actions plays all ordinary ranked games. If runners are busy or offline,
those games wait. The laptop verifies returns and plays only a due final.
GitHub currently draws twenty-seat games from fresh starts. Ordinary fifty-seat
and saved-position series stay paused. A final keeps its usual share, so after
its first game it can wait indefinitely for a GitHub result. While a final is
open the daily controller defers engine changes. Even with healthy runners,
a settled ranking can leave the final waiting until new AIs reopen the draw.

Run these as `python3 -m league <command>` in `ai`, or in the league's own copy `code/`, which the
background service uses:

| Command | What it does |
| --- | --- |
| `install <aoe-harness>` | copies a built harness, its source and the league into the league's directory |
| `probe` | records the fixed games, an hour of play each, that tell whether two AIs give the same orders; the league does it itself when there are none |
| `start` | runs it in the background, also after a crash or the next login |
| `status`, `table` | every mutator, candidate, game and cost now; all rated AIs, best first, with their best, typical and worst start |
| `final N` | the N best AIs and the old one play every second ranked game, until it is clear who is the strongest |
| `pause`, `resume` | freezes the league games at once, ends all else and starts nothing; goes on. While less than 5 GB of memory is free in a pause, the frozen games are given up one by one, the ones that ran shortest first and one of 50 realms last, until one is left: that one only when less than 3 GB is free |
| `stop` | ends it for good |
| `set leave=7500` | somebody needs that many MB: all games and builds are given up as soon as less is free, and nothing starts until `leave=0` |
| `set large=0` | no new game of 50 realms starts until `large=1`: for a day with many pauses, in which none of them would reach its end. The page says that they are off |
| `set workers=6 beside=2 mutators=3 minutes=60 plays=12` | games at once, games at once while a game server runs on the machine, mutators at once, their time and practice games: `kept=2` places of all are for them, no more and no fewer; with `plays=0` there are none |
| `set pacts=0` | no AI makes an alliance, all stay enemies. With `pacts=1`, the usual, only seats that share a founder stay enemies, and a game gives a third seat to a family only when nothing is open about anybody else or there are too few families. A final may say `"pacts": 0` for itself in `final.json`. Games without any pact count for their final only; in the row of an older game `pacts` names relatives that were allied in it, and there they do not count (`rating.counted`) |

It keeps 3 GB of memory and 12 GB of disk free for others, gives each game one processor and a memory
limit, and runs below everything else in priority. When it sees an `aoe-server` process, such as the
owner's game, only `beside` games go on (`beside=0`: nothing is played or built). League games freeze
within seconds and go on where they were after five minutes without a server; they are given up, one by one
in the same order as in a pause, only when less than 3 GB of memory is left. More than five games run only while 5 GB is free, and
end one by one down to five when less than 3 GB is, practice first, then the ones that ran shortest, one of 50 realms last. Tests and practice games end and start again. Because a league game may be
frozen for hours, an AI that hangs in one is found by the two-hour limit of the game, not of the answer.

Before `start` the directory needs `maps/` (prepared packages) and `arenas.json` (the cuts
to play, by kind of game). With a copy of the imported `civilisations.json` there (private game data), every seat
plays a civilisation drawn from the game's seed; without it all play the generic one.

The installer links the three cached GeoNames files into the league’s `geodata/` directory and
runs `make geodata-cities` for missing files. An explicit `AOE_GEODATA_CACHE` can also point
games and the spectator server at the same cache. A game writes human labels beside its
result in `<out>.places.jsonl`, one line per game, with realm names keyed by player number and
province labels in local tiles. The ranking still uses the original result. See the
[GeoNames credit and offline behaviour](geodata/licences.md).

Every map package must carry height data. Flat land counts: a filter that kept only hills left the league in and around
Anatolia until 29 December. Each entry of `arenas.json` names its `region`. A series draws the region first, each once before
any comes again and none of the last three at once, and then the place in it. Practice and trial games draw the same way.
The league reads `arenas.json` again before it starts games, so a changed list needs no restart. Check a new cut with a
short game of `ai-games` with all its seats before adding it.

## The mutators

`roster.json` in the league's directory, else the one in `ai/league/template`, says who may write: a list of
`{"name", "family", "cli", "model", "effort", "jobs", "on"}`. There are no rounds: `jobs` is a model's share of all jobs, the one
furthest behind its share writes next, and the games go on beside them.
One mutator of a family works at a time, or as many as its entry says with `at_once` (never more than one that costs
money). Practice leaves a place for a pending replay check or a due final. With `"trial": true` a model first gets a small job; if that yields no working
AI, its jobs go to the first model of its family. Every new author receives the same brief and an empty Player implementation.
Authors choose their starting points and list their IDs in the card's `from` array. The league also
compares sampled windows of 24 source tokens and records substantial code overlap in `similarity`.
Parents are declared sources with measured overlap, in declaration order. Only
the closest match can be added without a declaration, at 90% Jaccard similarity
or above. A declared tie wins. The full similarity list is separate.
A descendant founds a family of its own once more than a quarter of its code
is no longer the founder's. The comparison is with the founder of the line, so
many small steps count like one large one. A card's `roots` lists its founders.
A merge with little code of its own belongs to every line it came from. Members
of one family cannot ally and share the places a game has for a family.
After eight ranked games or removal, a returning author has priority over a new job.
Up to four sittings share time, practice games, large games and spend. Each restores
the submitted source, card and notes and lists results for all versions. FINISHED
or unchanged code ends the job. A later version enters beside the earlier one.
Both play, and only results can end either of them.
No new job has a preselected parent or a suggested strategy.

- `claude` and `codex` run on the owner's subscriptions. When one runs out, its mutator hands in what it has
  once it has played a game, otherwise its brief comes back later, and the others go on.
- `pi` runs any other model, named with its `provider`, and costs money. It needs a `cap_usd`, the most this entry
  may ever cost: without one it does not start, only one of an entry runs at a time, and a mutator is ended while two
  answers as dear as its dearest would still fit. They are off until
  the owner allows them: `python3 -m league allow "DeepSeek" 4` lets the league spend at most $4 on it, over all rounds
  (`allowed.json` in the league's directory, read at every job; no more than $4 a model), and `allow "DeepSeek" 0` ends
  it at once. A cap at the provider is still wise: what one answer costs is known only
  afterwards. Each answer counts at the price of the model's dearest provider, looked up when the job starts; a model whose
  price cannot be had does not start. The limit holds during a pause too. The key comes from the keyring at the start and goes to that process only. pi has no shell, and a
  sandbox shows it the game's source, the other AIs and its own directory, the only one it may write.

A mutator's `tool` can `check` (compiles, answers on recorded games, ten minutes of a real game, and says
READY or not), `play` a practice game (8 realms; up to three with 20, named opponents within the job allowance), tell
the `losses` of any AI, and read (`notes`) and add to (`note`) the notebook. A job of a model that costs money may cost
$0.85 at most and $0.50 for a trial; it is told what is left. A mutator the
league has to end hands in its last READY version.

In a practice game the league chooses the opponents, a rotating map and a seed, and it counts
(`authors/practice.py`): for the AIs of the league in it at once, with a stranger in the author's seat, and for the author's own AI
when the program that played, source and decisions a second, is the one it hands in. So an author cannot pick the games
that count for its AI: one against a rival it named counts for nobody. It can still hand in the version that had the most luck, so
a new AI may look a little too good until its ranked games.

### Asking a game

`tool settings` lists study maps, saved starts, opponents and civilisations. `tool study` reads one JSON
argument with optional stage, map, seed, minutes, pacts, save, seats (one "self") and civilisations in seat
order. A saved start already has a map and civilisations. A study never counts toward a rating.
`tool split <id>` reports mean fitness, sample sizes and parent comparisons on shared starts.
The nearest AI is measured between the first recorded Town Centers. Unknown historical values stay unknown.
`ai-games --study-trees <catalogue>` prints the SDK view locally. Keep this output outside Git and images.
`--seat-civilisations` takes comma-separated catalogue IDs in seat order for a fresh game.

Every game writes its events (`ai-games --events`, `events/<id>.tsv.gz`): each order with its verdict, each unit and building won or
lost with the one who did it, and every minute all units, buildings, stocks and what each realm sees of the others. Writing them
changes nothing in the game. `games` lists the games, `query <game> "SELECT ..."` asks one anything in SQLite, and
`state <game> <minute> <realm>` shows a realm at one moment. A question can only read, for 20 seconds and 200 rows. The first
question makes the database; the six used last are kept, and 3 GB of event files; the oldest go. The tables are in
`authors/briefs.py`, as the mutators read them.

## An AI is a program

`aoe-harness ai-games --programs seats.json` starts one process per seat (`[{"command": [...],
"decision_hz": 2}]`). Over its standard input and output the program gets the seat's welcome and then, for
each decision, what the seat received; it answers with orders (`aoe_sdk::program`, postcard frames with a
length in front). The match waits for each answer, so a game repeats exactly. A program that ends, answers
nonsense or needs more than `--answer-seconds` forfeits: its realm gets no more orders and the game goes on.
The match ends when one contender is left. `ai-games --unwatched` plays all land by the simpler rules of land that no
person watches, as most of a real match is; the result line says so. `aoe-harness ai-seat [config.json]` is the old AI as such a program.

`ai-games --save-end <file>` writes how the game stood at its end, and `<file>.json` with the tick and the seats left. `--from-end <file>`
starts another game from there, on the same cut, with one program for each realm that is left and `--ticks` more. The programs start
afresh, as the AIs of a loaded save do; a realm keeps its civilisation, technologies, land and orders.

`ai-games --events <file>` writes what happens in a game, gzipped, columns by tabs, the table's name first: each order with its
verdict, each unit and building won or lost with the one who did it, and every minute all units, buildings, stocks and what each
realm sees of the others. Writing it changes nothing in the game.
Units, buildings and technologies go by their real names, spelled without spaces (`ManAtArms`), a civilisation's own
too. A result's `own_units` lists those names in its censuses that only a civilisation brings.

The league puts every seat in a sandbox (`bwrap`: no network, no files but the program, no other process,
1 GB of memory) and builds candidates in a container without network. The source may not use files,
processes, threads, clocks or `unsafe`. A mutator may write only in its own directory; its one tool, which
hands requests to the league, lies outside it.

## How an AI is judged

1. Source and orders: the same code, or the same orders on the recorded games, as an earlier AI ends it.
2. Trial: one duel against the AI of which the least is known, which only shows that the program works; losing it ends nothing. A
   practice game that counts for the AI has shown that already. Two failed games, two
   games over their time or memory limit, or more than 25 ms of computing per decision, however few it takes, end an AI.
3. Ranked games: all against all, 20 or 50 realms. The ranking rests on them; the duel of the trial counts a little.

**Fitness** is what a game gives an AI. Who conquers all the others has 1. In a game that ends before that, it is the
square root of a realm's share of the strength of all realms: its soldiers by cost and health, and 50 for a Villager. A realm that
is out, or whose program failed, holds nothing from then on, but it has half of what that root was on average over the whole game;
so has the beaten one that holds less than that at the end. Falling late from a strong place counts for more than falling early, and falling
never pays. 3,066 of the 5,080 realms in the 254 ranked games of 25 December had fallen and got a flat 0 before. On these games this told AIs apart
better for the same games (in one result, the share of the AI is 0.16 of the share of luck, before 0.13) and foretold their results on other maps as well as before, from
games cut at 60 minutes a little better. The plain average over the game was worse at that: it rewards AIs that are strong early.

**A formula picks every next game** (`pick.py`), whenever a place gets free. One model holds all finished games together: the
score of a seat, its fitness less that of the others, is the strength of its AI, less theirs, plus how good the start is, plus luck. It
gives each AI a strength and an uncertainty. From that the league draws what may be true, 400 times, and gives the seats of the next game in turn to AIs
about which two draws disagree: on who is the best, and on who is among the best five. So seats go where the answer is
still open. The old AI has one seat in every game, no AI more than five.

- **Short and small games mislead**: they judge the same AI wrongly in the same way every time, and more of them do not cure it. Each
  stored game holds every minute, so 141 large games were judged as if they had ended early (2026-12-25). The lasting error at 20, 60,
  90 and 120 minutes was 0.075, 0.024, 0.015 and 0.005 of fitness, and 0.1 in duels, while true strengths differ by about 0.05. Sizes four and eight are estimated to lie between.
- **But an hour is long enough** (2027-01-02, 540 GitHub games of 20 realms with civilisations). Cut at minute 60 they rate 33 AIs as other games
  of 90 to 150 minutes do at their end: the correlation is 0.97 with luck taken out, 0.95 at minute 45 and 0.69 at minute 30. For its
  time such a game tells 5 times what one of 90 minutes tells and 8 times what one of 150 does, each game counted by itself. So three
  GitHub series in four on ordinary maps last 60 minutes. Those 33 AIs all run out of wood soon after the hour, though, and none prepares for it. One that
  does shows it only later, so the fourth goes on to 150 minutes. Wide maps keep their share and their 90 minutes.
- **Twenty realms foretell the great games**: in six nightly games of 99 realms and six hours, an AI leads by 0.8 ± 0.3 of what its games of
  20 say, 24 AIs compared. Names shuffled at random do as well in less than 1 % of tries. The lasting error between the two sizes is most likely under 0.02, and 0.03 is still possible. One
  night says little by itself: most of an AI's lead there is luck that does not come back the next night.
- **Past series** include fifty-seat games and continuations from saves.
  Their results still count. GitHub draws fresh twenty-seat starts. Unfinished
  ordinary local series no longer reserve a region or determine practice starts.
- **Room**: `ffa20-90-wide` gives 20 realms 960 x 960 tiles, four times the usual ground, as much for each as in the owner's own games.
  Its maps are `ffa20-wide` in `arenas.json`, marked `"wide": true`, with a `memory` limit of their own if they need one.
- **Water**: where a region has both, every second series there is on a map where realms start on both sides of water (`"water": true` in `arenas.json`), so an AI must
  cross it to conquer all. `ratings.json` has each AI's results by kind of map (`by_kind`: starts, fitness, times an even share).
  After its one duel an AI plays large games only.
- **Same starts**: a start decides more of a result than the difference between two AIs. Eight games are played on one map
  and seed, and each AI gets starts there that it had least often, so the model can tell a good start from a good AI.
- **Three titles**: the league looks for the strongest AI, for the strongest that thinks little and for the strongest whose play is light on
  the game server. AIs are in four groups by thinking and in three by server load (below), each group with all lighter ones in it. Every
  group asks who its strongest is, and seats go to the AIs for which that is open.
- **Weak**: once it has played a large game, an AI goes when its chance to be among the best five falls under 1 % in both: among those that
  think no more and among those as light on the server. The five
  with the most original styles among them stay as parents for the mutators, without games.
- **A copy**: where the styles of two AIs are near and single starts do not tell them apart (after 20 starts of each), the better one
  stays, whichever is older. If one is clearly lighter it stays, and the heavier one only when it is clearly stronger. If neither is, the
  weaker one goes. Nothing is decided before the server load of both is known and both had 100 starts, or one is clearly stronger. Clearly stronger: a chance of 84 % that it is.
  Clearly lighter: at most two thirds of the thinking, or four fifths of the server load. Until 2 January 2027 the newer one went; of 33 such
  pairs 13 of those gone were rated above the one that stayed. They are judged once more.

With realms outlasted instead of fitness, the formula was simulated before its use on 51 made-up tournaments of 36 AIs each, 24 of them handed in one by one, against the
fixed groups and rules before it. After 20 core-hours the AI it held for the best was on average 0.5 points weaker than the
true best (before: 1.8), the truly best AI had been thrown out in none (18 %), and 78 % of the weak half was gone (72 %). Most of
the gain is early: with equal seats for all and only the 1 % rule it was 0.7 points after 20 core-hours, and after 36 all but the same.
With all 36 AIs handed in at once the formula threw out the best in 2 of 51.

Such picking favours lucky AIs, so that one is the strongest is proven only in a
**final** (`finals.py`): fixed AIs, 150 minutes, maps of its own (`final` in `arenas.json`; without them the ranked ones), and
series in which every AI plays every start in turn. It has at most half of the ranked games, so the league goes on. After each whole series it
looks at the games of whole series only and, once each of its maps was played, ends when one AI is the strongest with a chance of 95 %, or after 75 games; the result is
`results/final-round-N.json`, finals being counted on. Looking often makes a wrong end a little likelier than 5 %. An AI proven better than the old one over 200
starts always competes for a place, also when it left as a near-copy. For many AIs `"turns": 4` in `final.json` plays only four games
on a map: with 20 AIs those five places apart in the list, `ais`, change places with each other and so compare on the same starts.

The rating is the same strength in points: the old AI stays at 1500, 100 points are 0.1 more fitness, and each has its uncertainty.
So the order of the table is the order the formula works with.

`python3 -m league compare` answers whether an AI is stronger than the old one, also from bad starts: each AI against
the old AI from the very same starts of the ranked games, or of the final while there is one. The 95 % range counts maps, not starts, because the starts
of one map hang together. Bad starts are the third of a map's starts where the other AIs did worst.

Style (`style.py`) is a few numbers from the minute-by-minute census: army mix, build order, aggression,
expansion, managers. The distance between two styles is 0 for the same play and about 1 for nothing in
common. How much one AI's numbers change from map to map is measured and taken off, and only AIs with
eight games are compared. `apart` looks finer, at 17 lines of units and seven kinds of buildings in three parts of the game: it asks
how often a single start is put to the right one of two AIs, against the same with the names mixed. No AI of 13 was told from itself. The best AI of each style lives on. Two AIs that count as
alike are equally strong as far as 33 pairs tell, while any two AIs differ by 43 points.
Thinking time counts too (`rating.py`), beside strength and never as a part of it. It sorts AIs into quick (up to 0.3 ms a decision), light (0.6 ms),
middle (1.2 ms) and heavy, at two decisions a second and as the middle of an AI's large games. 199 light ones,
as in a game of 200 realms, think with a quarter of one processor thread and middle ones with half, which leaves the game its ten ticks a
second; heavy ones are for games with few of them. Each AI is judged against those that think no more than it does: so no heavy
AI ends a light one, a heavy one must be stronger than all lighter ones, and `ratings.json` names the best of each level (`best_of_level`). Authors choose their own decision frequency.
In a game of GitHub's computers a decision counts as so many times what the old AI takes there. What a guest's report says of time and orders never
counts: a replay checks the result only. In realms of
thousands of units a decision costs more than in the league's games: that is not measured yet. Waste counters are recorded for reading only.

How an AI plays costs the game server too, mostly for moving and fighting units. `authors/cost.py` estimates it from the census, for the
first hour of every game of 20 realms played here or on GitHub, older ones from their recordings: 4.29 µs a tick for each unit that is not a Villager, 1.08 µs for each building and 1126 µs for each
order. These rates were fitted to the measured server time of 540 games; a game left out of the fit is foretold within 21 %, and knowing who
plays adds almost nothing. An AI is light up to 250 µs per realm and tick, middle up to 500, above that heavy: 199 light realms
take half of a processor thread at ten ticks a second, middle ones a whole one. On 1 January 2027 the old AI took 151 and the strongest ones 680
to 710. An AI not measured yet counts as heavy. `ratings.json` names the best of each level (`best_of_load`).

## The nightly game

The [nightly benchmark](scale/benchmark-stages.md) also plays for the ranking.
The league publishes sources, the ranking and each card's count of large games
to [AoeWorld-ais](https://github.com/Anko59/AoeWorld-ais) with its regular kit.
The plan pins that commit and the engine. All maintained players from the
engine enter, including the old AI. Add the first ten other active owner
entries by rating and up to ten more with the fewest large games. Guests sit
out. Only Rust source modules enter the generated offline builds. There is
one process per seat with a 1 GiB address limit. Kit entries use the league
template and their own diplomacy. A failed build on the nightly engine
forfeits that entry's seats at the start of the leg. The field repeats evenly to fill 99 seats and the run
number shuffles the starts. The scripted player has seat zero and no rating.
The artifact records each seat's name, ID, source revision and results.

In the installed league directory run `python3 -m league nightly` each morning
with read access to GitHub Actions. It checks recent `dev` runs since this
round's engine was installed, reads only the completed score artifact and
leaves a file for the running service. Only the service appends to the ledger.
A repeat fetch or a restart after appending cannot count a run twice.

Each AI start counts in the separate six-hour setting `ffa100-360`, even
when `dev` differs from the round engine. The initial weights are estimates.
Runner CPU time stays out of laptop costs. Games gives the engine and any
mismatch, mean fitness of the leader and the forecasts. Fit the model
separately on ranked games of 20 and of 50 finished before the run began.
For each size count pairs whose predicted order matches their order by mean
nightly fitness, leaving out ties and AIs without evidence at that size.

## CPU reports for league games

The league writes two CPU times per decision to ratings.json and LESSONS.md. The median for selection
(selection_us_per_decision) can include larger games. The mean in the sample (thinking_us_per_decision)
divides total decision time by decisions in the same games used for the server estimate.
A local play-cost.json supplies the round, the list of building names, a table of historical samples
by game ID (archive), and five nonnegative CPU rates (us). The rates apply to realm ticks,
villager ticks, other unit ticks, building ticks and orders, in that order. Fit these rates to
whole-game CPU microseconds after subtracting the seat programs’ decision times. The fit includes
server overhead. A zero coefficient can reflect correlated inputs. It does not show that work was free.

The play_cost field uses successful league games of 20 realms from fresh starts. The census between
samples is averaged at its two ends. Divide CPU totals by seat ticks for a realm and by unit ticks
for a unit. The split command also shows the available group order counts (march) and separate
saved-position measurements (study). Missing measurements are null. None of these figures enter
the draw, copy checks, ratings, classes or survival decisions. Those use the median decision time and the server load of the
ranking (above), which has rates of its own.

## Levels on the new-game screen

Each AI opponent of a new game can be light, middle or heavy (#2440). The level is the computing time per
decision, not strength. `LEVELS` in `crates/ai/src/levels.rs` lists the AIs this build has: level, the
tournament's id, rating, uncertainty and how it plays. A level is offered only when its rating is further
from every lighter offered one than both uncertainties together. With one level the screen says nothing.
Two are offered: the old AI (light, 1500 by definition) and Harvest Ledger (middle), the winner of the second
final, in `crates/ai/src/levels/harvest_ledger/`. A seat nobody chose a level for plays the strongest that is not
heavy: Harvest Ledger. The league knows no alliances, so the old AI speaks for such a realm (`Diplomat`). That final was
played by 20 realms on maps of 480 tiles, not by the owner's 200 on a world. At 2 decisions a second of 0.79 ms, 199 realms of
Harvest Ledger take 31 % of one processor core at real speed, those of the old AI (0.38 ms) 15 %; big realms cost more.
The limits were 3 and 10 ms until every one of 40 AIs turned out to need less than 1.1.

"Mix of the best" gives every computer player one of the AIs of `LEVELS` that have a `family`, one AI of each family.
Each plays as many seats as any other, or one more, and the seed of the game says who sits where (`levels::deal`).
Beside Harvest Ledger these are Iron Castle Tide, Wind behind the Swords, Knight Wave Harvest and Storm and Tide. Storm
and Tide is a middle one, the other three are light; all four play
only in the mix: a level has one AI, and the old one stays the light level, as what a player compares with.
The scoreboard names the AI of each realm (`GET /skirmish/players`). What the seats' thinking costs is the benchmark row `cost.counted.phases.ai_seats`. The screen offers the mix when there are two such AIs.

`POST /skirmish` takes `levels`, one `"light"`, `"middle"`, `"heavy"`, `"mix"` or null per opponent; null plays
the `usual_level` that `GET /skirmish` names. Other names and levels not offered are refused. Levels need the server's own AI runtime. A
saved game's card keeps each seat's AI id; should the server no longer have it, the old AI plays that
seat and the log says so. `GET /admin/match` shows each seat's `level` and `ai`.

To add a merged winner:

1. Put its `ai.rs` and `ai/` into a crate that `aoe-ai` can depend on (or a module of it), with the
   implementation of `aoe_sdk::program::Player` as a `Send + Sync` type.
2. Add its row to `LEVELS`: the level of its `weight`, its id, rating and error from the league's results,
   and `Play::Player { decision_hz, make }` with the `decision_hz` of its `candidate.json`. A winner that is
   only tunables of the old AI uses `Play::Brain`. For the mix it also needs a `family`.
3. Update the test `this_build_has_todays_ai_and_the_winner_and_unique_ids`.

A winner playing in process has none of the league's sandbox or query limit: review its code as any other.

## Files

`candidates/<id>/` holds the source, program and `candidate.json` of an AI (mutator, effort, tokens, cost, parents,
idea, state and why), `games/<id>.json.gz` the full record of a game, `games.jsonl` one summary per game,
`recordings/<revision>/<id>/` a ranked game, to [watch or film](spectator.md) with a build of that revision,
`notebook.md` what the mutators wrote down for each other, `spent.json` the money by roster entry, `limits.json` (a list of
sentences, if you write one) what the page should say is wrong in this round,
`results/` what the public page reads (`status.json`: everything at work now), `log.txt` what happened.

## Where AIs run

The server plays its own AI seats in native Rust through the [SDK](ai-sdk.md).
In the tournament every AI is a program of its own in a sandbox without network and with a limit on
time and memory. Guests write theirs with [the guest kit](../ai/league/guest/README.md).

## WASM was measured and not used

On 2026-12-20 an experiment ran the same small decision for 20 bots natively and as WASM in wasmtime
([#2384](https://github.com/Anko59/AoeWorld/issues/2384)). It chose WASM, for its isolation. The
sandboxed programs gave that isolation without a second runtime, so nothing was built on it.

| Measure | Native | WASM |
| --- | --- | --- |
| Decision p50 / p95 / max | 81 / 108 / 161 us | 187 / 251 / 402 us |
| Fuel per decision (about instructions) | not measured | 3.3 M |
| Rebuild after a one-line edit, tiny crate | 0.28 s | 0.23 s |
| Rebuild after a one-line edit, `aoe-ai` | 1.3 to 2.5 s | not measured |
| Compile of the module, once | none | 55 ms for 25 KB |
| Linear memory per bot | none beyond the process | 1.13 MiB |

All 4,000 decisions were identical. It was one run on a shared machine, with a stand-in for a real AI.

If a WASM backend is ever wanted, the experiment (`crates/ai-runtime-bench`, `crates/ai-decide`,
`make ai-runtime-bench`) is complete in commit `a4ddfa38a`.

## Optional tournament opponents

Run `make ai-pool` from the game checkout. Use `target/release/aoe-server-pool`
in place of `aoe-server` for play. The ordinary build and pull requests need no
AI archive. The six programs maintained with the game keep the normal level choices.
The optional build also deals today's AI and the successful batch entries into
**Mix of the best**. It uses the existing seeded deal, scoreboard names and save IDs.
A missing ID on load or an unwinding pool panic gives the seat to today's AI and
logs the change. A panic discards that decision and the next uses the existing
seat mirror and sequence. A linked player shares the process. This cannot recover
from a hang, process abort or memory exhaustion.

[The list](../crates/harness/src/ai_games/pool/batch.json) pins one revision of Anko59/AoeWorld-ais.
Use only trusted local authors. This build runs native Rust with server privileges.
A new batch replaces the list. Choose active light and middle entries, strongest
lower rating bound first within each family, one family each before repeats.
Skip guests, maintained IDs and copies. This batch uses the league's active style
filter and skips a sampled token-window Jaccard overlap of 97% or more with any
previous pick or maintained winner. The proposed total CPU rule is off.

The harness reads Rust modules from the pinned Git objects and supplies its own
manifests. Each crate has to build against this checkout and play 300 ticks against
today's AI on a small map. A failure leaves that entry out with a line in the log.
The survivors link into a separate play binary outside the game workspace, one
implementation per AI with independent state per seat. No per-seat processes run.

On 27 December, replaying two league recordings through Storm and Tide gave
14,639 and 12,213 outgoing messages both ways. Processing an already decoded
delivery locally took 309 and 346 µs of CPU on average. Encoding, sending to a
seat process and receiving its reply, including the child's CPU, took 637 and
753 µs. Private memory at the end for the single-seat driver was 5.3 and 4.9 MiB
locally and 4.0 and 3.5 MiB across parent and child. Shared executable pages are
excluded. These are replay measurements on the league SDK, not a live match
or a measure of incremental memory for hundreds of seats.
