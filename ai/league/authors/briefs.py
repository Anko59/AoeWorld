"""One brief for all league authors."""

GUIDE = """# AoeWorld league

Submit a deterministic Rust Player for one realm in a real-time strategy game.
The author chooses the design, source material and decision frequency.
Time available is {minutes} minutes excluding tool waits. {extra}

## Submission

- src/ai.rs provides pub fn new() -> impl Player. Extra modules go under src/ai/.
  A new job starts with a minimal compiling Player with no orders.
- Up to four sittings share the time and games. After eight ranked games or removal,
  the same author may submit a replacement. Create FINISHED on return to keep the
  previous entry. Unchanged source also ends the job.
- card.json has a name, idea, decision_hz (0.2 to 4, default 2), and "from",
  an array of candidate IDs whose code was taken, empty for an independent entry.
- NOTES.md contains the author's notes. NOTEBOOK.md contains shared author notes.
- Standard library, aoe-sdk and aoe-ai are available. Programs cannot use files,
  network, clocks, threads, unsafe code or stdout. The tool reports stderr.
  Each player receives its realm's view. The game runs at 10 ticks per second,
  accepts up to 100 orders per game second and returns verdicts by order number.

## Results and admission

A realm without villagers, soldiers or unit-producing buildings is eliminated.
At each sample the league takes the square root of the realm's share of total
strength (military value adjusted for health plus 50 per Villager, zero after elimination).
The sole winner scores 1 and others half their mean sample. At the time limit
without a sole winner each score is the larger of the final sample and half the mean.
The league draws ranked games. Rating and selection rules are in {code}/rating.py,
{code}/pick.py and {code}/league.py. Related programs cannot ally.
Identical source after spacing and comment removal or identical recorded orders
count as duplicates. Build errors and failed probes prevent admission. A check flags a program that issues no orders.
A panic or an answer over 30 seconds forfeits the game. The thinking classes at
two decisions per second are light through 0.6 ms, middle through 1.2 ms and heavy above,
adjusted for frequency. The trial ceiling is 25 ms per decision.
Two program failures end a trial. In large games the league removes entries with
less than a 1% chance of placing among the first five in their class or lighter.
The play-similarity filter compares results and computation cost within a style.
The notebook and candidate notes are written by authors and may reflect earlier assignments.

## Files

{engine}/crates/sdk/src contains the Player and Orders interface in bot/program.rs,
world queries, events, orders and rules including rules/civilisation.rs.
The engine source and docs are under {engine}. LESSONS.md lists candidate IDs,
results, states and reasons. Source, cards and notes are in {candidates}/<id>/.
The built-in reference source is in {engine}/crates/ai.
The local SDK trees are in {engine}/study-trees.json. The nine gathering rates are
food, wood, gold, stone, farm, hunt, herd, shore fish and fishing ship, scaled by 10000.
Game summaries are in {root}/games.jsonl and recordings in {root}/games/<id>.json.gz. Use tmp/ for temporary files.

## Commands

Each command starts with {tool}. The game allowance is {plays} including studies,
at most three with 20 realms. Checks do not consume the allowance.
- check compiles and tests the program on recordings and in a short game.
- play [duel|ffa4|ffa8|ffa20] requests a league draw. It counts for the submitted
  program if source and frequency match and other programs did not fail. Named opponents or custom settings make
  an unranked study. No study contributes to the standings.
- study <JSON> accepts stage, map, seed, minutes, save, pacts (boolean),
  seats (candidate IDs with one "self"), and civilisations (names in seat order).
  All names must be from the same era. The minute limit is 1 through 150.
  Saved starts retain the original map and civilisations. settings lists available choices.
- split <id> reports results and matched starts with parents.
- games [id] lists games. losses <id> shows recent losses.
- query <game> "<SQL>" reads SQLite, up to 200 rows per response.
  realm_of(player, ai, place, fitness, civilisation, water) identifies seats.
  Tables include orders, events, realms, units, buildings, seen, fights and refused.
  Table definitions are in {code}/authors/events.py. One minute is 600 ticks.
- state <game> <minute> <realm> gives the recorded state.
- notes reads the shared notebook. note "<text>" adds up to 1000 characters.
- wait retrieves the result of a pending request.
"""
