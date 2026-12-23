# The AI league (#2316)

The aim is the best AI for the game: one that does well against many others at once on very large real maps,
with any civilisation and from any start, the poor ones too. Coding agents, the *mutators*, take the AIs there
are and make better ones; the league plays them, ranks them and keeps the best of each style. The mutators
work together: all code, results and lost games are open to all of them, and they share one notebook.

Nothing needs a person between `start` and `pause`. The code is `ai/league` (Python standard library), the games
are `make ai-games` with `--programs`, and everything it makes stays in one directory outside Git
(`AOE_LEAGUE_ROOT`). Why it is built this way: [ADR 0007](adr/0007-ai-evolution.md).

## Running it

Run these as `python3 -m league <command>` in `ai`, or in the league's own copy `code/`, which the
background service uses:

| Command | What it does |
| --- | --- |
| `install <aoe-harness>` | copies a built harness, its source and the league into the league's directory |
| `probe` | records the fixed games, an hour of play each, that tell whether two AIs give the same orders; the league does it itself when there are none |
| `start` | runs it in the background, also after a crash or the next login |
| `status`, `table` | every mutator, candidate, game and cost now; all rated AIs, best first, with their best, typical and worst start |
| `final N` | the N best AIs and today's play all ranked games, until `final.json` is taken away; fix its end before it starts |
| `pause`, `resume` | ends all games at once and starts nothing; goes on |
| `stop` | ends it for good |
| `set workers=8 beside=2 mutators=3 minutes=60 plays=12` | games at once, games at once while a game server runs on the machine, mutators at once, their time and practice games |

It keeps 3 GB of memory and 12 GB of disk free for others, gives each game one processor and a memory
limit, and runs below everything else in priority. When it sees an `aoe-server` process, such as the
owner's game, only `beside` games go on (`beside=0`: nothing is played or built). League games freeze
within seconds and go on where they were after five minutes without a server; they are given up, one by one,
only when less than 3 GB of memory is left. More than five games run only while 4.5 GB is free, and the
youngest end, one by one down to five, when less than 3 GB is. Tests and practice games end and start again. Because a league game may be
frozen for hours, an AI that hangs in one is found by the two-hour limit of the game, not of the answer.

Before `start` the directory needs `maps/` (prepared packages) and `arenas.json` (the cuts
to play, by kind of game). With a copy of the imported `civilisations.json` there (private game data), every seat
plays a civilisation drawn from the game's seed; without it all play the generic one.

## The mutators

`roster.json` in the league's directory, else the one in `ai/league`, says who may write: a list of
`{"name", "family", "cli", "model", "effort", "jobs", "on"}`. A round is over when all `jobs` are given out; the games go on.
One mutator of a family works at a time. With `"trial": true` a model first gets a small job; if that yields no working
AI, its jobs go to the first model of its family. Of 24 jobs 14 improve an AI, five join two AIs, five start from
scratch, and a model starts from different AIs each time.

- `claude` and `codex` run on the owner's subscriptions. When one runs out, its mutator hands in what it has
  once it has played a game, otherwise its brief comes back later, and the others go on.
- `pi` runs any other model, named with its `provider`, and costs money. It needs a `cap_usd`, the most this entry
  may ever cost: without one it does not start, only one of an entry runs at a time, and a mutator is ended while two
  answers as dear as its dearest would still fit. They are off until
  the owner allows them: `python3 -m league allow "DeepSeek" 4` lets the league spend at most $4 on it, over all rounds
  (`allowed.json` in the league's directory, read at every job; no more than $4 a model), and `allow "DeepSeek" 0` ends
  it at once. A cap at the provider is still wise: what one answer costs is known only
  afterwards. The key comes from the keyring at the start and goes to that process only. pi has no shell, and a
  sandbox shows it the game's source, the other AIs and its own directory, the only one it may write.

A mutator's `tool` can `check` (compiles, answers on recorded games, ten minutes of a real game, and says
READY or not), `play` a whole practice game, tell the `losses` of any AI, and read (`notes`) and add to (`note`) the notebook. A model that costs money gets an equal part of what it
has left for each job, $0.85 at most and $0.50 for a trial; it is told what is left and to finish at 60 %. A mutator the
league has to end hands in its last READY version.

## An AI is a program

`aoe-harness ai-games --programs seats.json` starts one process per seat (`[{"command": [...],
"decision_hz": 2}]`). Over its standard input and output the program gets the seat's welcome and then, for
each decision, what the seat received; it answers with orders (`aoe_sdk::program`, postcard frames with a
length in front). The match waits for each answer, so a game repeats exactly. A program that ends, answers
nonsense or needs more than `--answer-seconds` forfeits: its realm gets no more orders and the game goes on.
The match ends when one contender is left. `aoe-harness ai-seat [config.json]` is today's AI as such a program.

The league puts every seat in a sandbox (`bwrap`: no network, no files but the program, no other process,
1 GB of memory) and builds candidates in a container without network. The source may not use files,
processes, threads, clocks or `unsafe`. A mutator may write only in its own directory; its one tool, which
hands requests to the league, lies outside it.

## How an AI is judged

1. Source and orders: the same code, or the same orders on the recorded games, as an earlier AI ends it.
2. Trial: three duels, against the example, today's AI and its nearest peer. They only sort out what does not work:
   two losses to the example, two failed games, two games over their time or memory limit, or more than 25 ms of
   computing per decision end it.
3. Ranked games: all against all, 20 realms on the largest cuts. Nothing else counts for the ranking.

Ranked games come in series. A series is one map with one seed, so the same starts and civilisations, played as often as
it has AIs; each time all AIs move one seat on. Every AI plays every start, so no AI is better because it
got the better place. The first series of a new AI goes before all others and holds four to six AIs, so its first 20
starts take four to six games. `starts` in `rating.py` compares it with the others from the very same start: its best,
typical and worst, and its lead over them.

The rating (`rating.py`) fits all ranked games together: a pair of seats of an n-seat game counts 2/n of a duel,
today's AI stays at 1500, and each rating has its uncertainty. Only who lasted longer counts. Realms still
standing at the time limit share the place. Ranked games stop after 90 minutes of game time and take little more than half the
time of 150: in the first 120 games the ranking was nearly the same (rank correlation 0.97, one start against itself 0.96),
and the proof for the finalists as sure. Games of a final still last 150 minutes. An AI made for the late game could look weak
at 90, so `final` also takes every AI whose share of all realms' strength still clearly rises between minute 60 and 90 and
whose rating with its uncertainty reaches the last finalist's, even one that left as not better. An AI proven better
than today's over 200 starts always competes for a place, also when it left as a near-copy.

An AI leaves the ranked games when it is clearly not better than today's: from 20 starts on, when even the upper end of its lead (one
side, 95 %) is under 5 points. The rule is the same for all and only ends an AI, so luck cannot make a winner by it. After 200 starts an AI
rests until a final and gives its seats to those still uncertain.

`python3 -m league compare` answers whether an AI is stronger than today's, also from bad starts: each AI against
today's AI from the very same starts of the ranked games. The 95 % range counts maps, not starts, because the starts
of one map hang together. Bad starts are the third of a map's starts where the other AIs did worst. Its second reading also
puts a realm ahead that ends with twice the soldiers and twice the Villagers of another.

Style (`style.py`) is a few numbers from the minute-by-minute census: army mix, build order, aggression,
expansion, managers. The distance between two styles is 0 for the same play and about 1 for nothing in
common. How much one AI's numbers change from map to map is measured and taken off, and only AIs with
eight games are compared. The best AI of each style lives on; a near-copy must be better by more than both
uncertainties, and gets up to 100 starts to show it while it is ahead.
Computing per decision sorts AIs into light (up to 3 ms), middle (10 ms) and heavy (25 ms); waste counters are recorded for reading only.

## Files

`candidates/<id>/` holds the source, program and `candidate.json` of an AI (mutator, effort, tokens, cost, parents,
idea, state and why), `games/<id>.json.gz` the full record of a game, `games.jsonl` one summary per game,
`notebook.md` what the mutators wrote down for each other, `spent.json` the money by roster entry, `limits.json` (a list of
sentences, if you write one) what the page should say is wrong in this round,
`results/` what the public page reads (`status.json`: everything at work now), `log.txt` what happened.
