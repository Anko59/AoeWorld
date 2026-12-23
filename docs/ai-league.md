# The AI league (#2316)

Coding agents write whole AIs, the AIs play each other on cuts of real maps, and nothing needs a person
between `start` and `pause`. The code is `ai/league` (Python standard library), the games are
`make ai-games` with `--programs`, and everything it makes stays in one directory outside Git
(`AOE_LEAGUE_ROOT`). Why it is built this way: [ADR 0007](adr/0007-ai-evolution.md).

## Running it

Run these as `python3 -m league <command>` in `ai`, or in the league's own copy `code/`, which the
background service uses:

| Command | What it does |
| --- | --- |
| `install <aoe-harness>` | copies a built harness, its source and the league into the league's directory |
| `probe` | records the fixed games that tell whether two AIs give the same orders; the league does it itself when there are none |
| `start` | runs it in the background, also after a crash or the next login |
| `status`, `table` | what it does now; all rated AIs, best first |
| `pause`, `resume` | ends all games at once and starts nothing; goes on |
| `stop` | ends it for good |
| `set workers=8 beside=2 authors=3 minutes=60 plays=12` | games at once, games at once while a game server runs on the machine, author agents at once, their time and practice games |

It keeps 3 GB of memory and 12 GB of disk free for others, gives each game one processor and a memory
limit, and runs below everything else in priority. When it sees an `aoe-server` process, such as the
owner's game, it ends all but `beside` games within seconds (`beside=0`: nothing is played or built); it
takes the whole machine again after five minutes without one. `claude=0` or `codex=0` starts no author of
that subscription. An author whose subscription runs out hands in what it has once it has played a game;
otherwise its brief comes back later, and the other subscription goes on.

Before `start` the directory needs `maps/` (prepared packages) and `arenas.json` (the cuts
to play, by kind of game).

## An AI is a program

`aoe-harness ai-games --programs seats.json` starts one process per seat (`[{"command": [...],
"decision_hz": 2}]`). Over its standard input and output the program gets the seat's welcome and then, for
each decision, what the seat received; it answers with orders (`aoe_sdk::program`, postcard frames with a
length in front). The match waits for each answer, so a game repeats exactly. A program that ends, answers
nonsense or needs more than `--answer-seconds` forfeits: its realm gets no more orders and the game goes on.
The match ends when one contender is left. `aoe-harness ai-seat [config.json]` is today's AI as such a program.

The league puts every seat in a sandbox (`bwrap`: no network, no files but the program, no other process,
1 GB of memory) and builds candidates in a container without network. The source may not use files,
processes, threads, clocks or `unsafe`. An author may write only in its own directory; its one tool, which
hands requests to the league, lies outside it.

## How an AI is judged

1. Source and orders: the same code, or the same orders on the recorded games, as an earlier AI ends it.
2. Trial: a duel against the example, then five more against today's AI and its nearest peers.
   Two losses to the example, two failed games, two games over their time or memory limit, or more than 25 ms of
   computing per decision end it.
3. League games of 2, 4, 8 and 20 realms, 30, 20, 20 and 30% of the playing time.

The rating (`rating.py`) fits all games together: a pair of seats of an n-seat game counts 2/n of a duel,
today's AI stays at 1500, and each rating has its uncertainty. Only who lasted longer counts. Realms still
standing at the time limit share the place.

Style (`style.py`) is a few numbers from the minute-by-minute census: army mix, build order, aggression,
expansion, managers. The distance between two styles is 0 for the same play and about 1 for nothing in
common. How much one AI's numbers change from map to map is measured and taken off, and only AIs with
eight games are compared. The best AI of each style lives on; a near-copy must be better by more than both uncertainties.
Computing per decision sorts AIs into light (up to 3 ms), middle (10 ms) and heavy (25 ms); waste counters are recorded for reading only.

## Files

`candidates/<id>/` holds the source, program and `candidate.json` of an AI (author, effort, tokens, parents,
idea, state and why), `games/<id>.json.gz` the full record of a game, `games.jsonl` one summary per game,
`results/` what the public page reads, `log.txt` what happened.
