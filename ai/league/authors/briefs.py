"""One brief for all league authors."""

KINGDOMS = """## Kingdoms and deals

Each realm starts with one King. His death defeats the realm. A seated King's
Town Center or Castle is the capital. Away from a seat he has no capital.
After three continuous minutes away he is in exile until seated again.

Hits never hand a completed Town Center or Castle over, and at zero health it
is destroyed. To take one, keep soldiers within 10 tiles of it for 20 seconds
with none of its owner's or a rival's soldiers there. That works at half health
or less, or at a quarter or less when a King or manager is inside and the King
is not in exile. A seat above half health is never taken. A taken seat brings
its domain. Below a quarter health soldiers stop shooting it while it can still
be taken; after 30 seconds in which nobody can take it they shoot again.
Order::Raze with raze set to true lets soldiers destroy a visible, completed
enemy Town Center or Castle. Setting raze to false cancels the order.
Building::occupation() returns the occupying PlayerId and progress in fifteenths,
or None without progress or sight.
A ruin below a quarter with no manager, defender or repair
burns down, except a realm's last one. Capture of the capital or last
completed seat kills the King and transfers the kingdom to the conqueror.
Governors manage provinces and can found Town Centers and set resource shares.

World::king() reports the King and capital or the tick exile begins.
Directed diplomacy requires contact. World::met_realms() lists contacts oldest first. In events, what='met' names the other realm in by.
World::diplomacy() includes deals and truces. Order::Deal supports offers,
counteroffers, acceptance, refusal and withdrawal. Either side can exchange
resources and land (domains or provinces). Terms can set a mutual stance
and a timed truce. During a truce the two realms cannot attack each other.
Related programs cannot make deals or ally. The orders table records Deal orders.

The events table records seat_captured, manager_killed, king_killed and
kingdom_taken against the losing player. In units, inside is the building ID
of a garrisoned unit. A game minute is 600 ticks.
"""

GUIDE = """# AoeWorld league

The league seeks the strongest AI for free-for-all games with very many realms
on large maps of real terrain, with any civilisation and from any start,
good or terrible. It also seeks the strongest AI that thinks little, and the
strongest whose play is light on the game server. Authors cooperate. Your code
and notes are available to others, and theirs to you. About a hundred AIs already
play. Of two that play alike only the stronger or the lighter one stays.

Make the strongest deterministic Rust Player you can in the time available.
Test it in games. Passing the first check establishes that it runs.
The full hour and twelve games of a regular job belong to its author across
all sittings. Unused time and games never go to another author.
The allowances below are what remains for this sitting.
The author chooses the design, source material and decision frequency.
Time available is {minutes} minutes excluding tool waits. {extra}

## Submission

- src/ai.rs provides pub fn new() -> impl Player. Extra modules go under src/ai/.
  A new job starts with a minimal compiling Player with no orders.
- Up to four sittings share the time and games. After eight ranked games or removal,
  the same author may submit another version. Every version is ranked by its own games
  and earlier ones stay in. FINISHED or unchanged source on return ends the job.
- card.json has a name, idea, decision_hz (0.2 to 4, default 2), and "from",
  an array of candidate IDs whose code was taken, empty for an independent entry.
- NOTES.md contains the author's notes. NOTEBOOK.md contains shared author notes.
- Standard library, aoe-sdk and aoe-ai are available. Programs cannot use files,
  network, clocks, threads, unsafe code or stdout. The tool reports stderr.
  Each player receives its realm's view. The game runs at 10 ticks per second,
  accepts up to 100 orders per game second and returns verdicts by order number.

""" + KINGDOMS + """
## Results and admission

At each sample the league takes the square root of the realm's share of total
strength (military value adjusted for health plus 50 per Villager, zero after elimination).
The sole winner scores 1 and others half their mean sample. At the time limit
without a sole winner each score is the larger of the final sample and half the mean.
The league draws ranked games. Rating and selection rules are in {code}/rating.py,
{code}/pick.py and {code}/league.py.
Identical source after spacing and comment removal counts as a duplicate. Build errors and failed probes prevent admission. A check flags a program that issues no orders.
A panic or an answer over 30 seconds forfeits the game. The thinking classes at
two decisions per second are quick through 0.3 ms, light through 0.6 ms, middle through 1.2 ms and heavy above,
adjusted for frequency. The trial ceiling is 25 ms per decision.
An order costs the server about 1.1 ms, each unit but a Villager 4.3 µs a tick, each
building 1.1 µs. Over the first hour a realm is light up to 250 µs a tick, middle up to
500 and heavy above.
Two program failures end a trial. In large games the league removes entries with
less than a 1% chance of placing among the first five in their class or lighter, by
thinking and by server load.
The play-similarity filter compares results and computation cost within a style.
PATCHNOTES.md lists rule changes by engine.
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

Each command starts with {tool}. The game allowance is {plays} including studies. Checks do not consume the allowance.
- take <id> copies that candidate’s src into yours. Add --force to overwrite edits.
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
- orders lists games, realms and refusals per order and engine in recorded league games.
- notes reads the shared notebook. note "<text>" adds up to 1000 characters.
- wait retrieves the result of a pending request.

## Reports

When a recording shows the game or the SDK doing something its rules do not explain,
`report bug "<text>" [game [minute|tick=N [realm [unit|x,y]]]]` is how the makers hear of it; notes are not
read for this. Tournament ideas and balance wishes go the same way, as `report tournament` or
`report balance`. A report counts neither for nor against you.
"""
