"""What each author agent is asked for. Every brief is a different way to win; none starts from
today's AI except the few that say so."""

SCRATCH = [
    ("feudal archers", "Win with ranged units early. Reach the Feudal Age fast, mass Archers behind a thin screen, keep them at range and take away the enemy's Villagers and wood lines before he has an answer. Keep the pressure on until he is dead."),
    ("barracks rush", "Win before the enemy has an army. Train Militia or Spearmen almost at once from two Barracks, attack the enemy Town Center area with your first group, never stop reinforcing, and only then grow your own economy."),
    ("knight wave", "Skip early fighting. Reach the Castle Age as fast as the economy allows, then send wave after wave of heavy cavalry at the weakest reachable enemy base."),
    ("boom then flood", "Grow the largest economy in the game: many Villagers, several Town Centers, farms before food runs out. Defend with little, then flood the map with whatever counters the enemy's army and never let production stop."),
    ("steward realm", "Let managers run the economy. Seat Stewards in Town Centers as early as possible, found new Town Centers for more Stewards, tune their resource shares to what you need next, and spend your own decisions on war."),
    ("general staff", "Let Generals run the war. Raise Generals early in the Castle Age, let them recruit a balanced army with their own Train and mix settings, and command them as whole armies on several fronts."),
    ("many small raids", "Never fight one large battle. Keep several small fast groups that hit Villagers, camps and lone buildings in different places at the same time and leave before the enemy army arrives. Win by starving him."),
    ("one deadly ball", "Fight rarely and with everything. Keep one army together, move it as one, attack only when it is clearly stronger than what it can meet, and after a won fight go straight for the Town Center and finish the realm."),
    ("castle creep", "Win with buildings. Take stone early, put Towers and then Castles ever closer to the enemy, fight only under their fire, and train at the front."),
    ("siege train", "Buildings decide games. Reach siege weapons quickly, escort them with infantry, and take apart enemy bases one building at a time, nearest first, with a plan for every one of them."),
    ("counter everything", "Always scout, always count what the enemy has, and train the exact counters from the rules tables. Fight where your counters meet his units and avoid what beats you."),
    ("vulture", "In games of many realms, survive and grow while others fight. Watch for a realm that has just lost its army or its Villagers and finish it at once. Take its land. In a duel, punish every failed attack with an immediate counter-attack."),
    ("diplomat", "In games of many realms, use alliances and peace to never fight two enemies at once. Agree with neighbours, attack together or behind their backs, and be the last one standing. In a duel, play a solid army game."),
    ("land grabber", "Expand without pause. New Town Centers on every good resource site, defended by a Tower each, so that losing one never matters. Out-produce everybody and overrun the nearest enemy with sheer numbers."),
    ("hill holder", "Ground matters: hitting from higher ground does a quarter more damage, hitting uphill a quarter less. Learn heights by watching where fights go well, hold passes and slopes near the enemy, draw him in and beat him there, then push."),
    ("horse archer", "Speed and range. Live from cavalry that shoots or runs down archers, keep moving, never stand in front of infantry or Castles, and trade well in every single fight."),
    ("tower start", "Open with a forward Villager group that raises Towers beside the enemy's wood and gold in the Feudal Age, then turn that hold into a win with infantry."),
    ("infantry tide", "One cheap line of infantry with all its upgrades from the Blacksmith and Barracks, trained from many Barracks close to the front, attacking without pause from the Feudal Age to the end."),
    ("water first", "Where there is water, take it: fishing for food, warships to own the shore, landings behind the enemy. Where there is none, play a plain fast land game and do not waste a second on ships."),
    ("minimal mind", "The lightest AI that still wins: very few orders, only the ones that matter, almost no computing per decision (well under a millisecond), decisions once every two seconds. Prefer standing instructions to units, rally points and managers."),
    ("planner", "Look ahead. Hold an explicit plan with goals and deadlines (Villagers, ages, buildings, army, attack times), compute what each needs, shift workers so that nothing waits, and change the plan when scouting says so."),
    ("fast imperial", "Turtle behind walls and one Castle with the smallest army that survives, reach the Imperial Age far before anyone else, and end the game with its best units and upgrades."),
]

REFERENCE = [
    ("today's AI, new army command", "Build on today's AI (crate `aoe-ai`, class `aoe_ai::Brain` with `aoe_ai::program::BrainPlayer`) and replace how it commits and marches its army by your own implementation of `aoe_ai::Candidate`. The economy stays. Your army must actually fight and finish realms."),
    ("today's AI, war council", "Wrap today's AI (`aoe_ai::program::BrainPlayer`) in your own player that owns all soldiers: filter or replace its military orders and command the army yourself with a clearly different idea of war, while it runs the economy."),
]

REWRITE = """Take the AI in `parent/` as your starting point and rewrite it. Keep the idea that makes it
special, throw out what loses its games, and add what it lacks. Its results and the stories of its
games are in `LESSONS.md` and `parent/games.txt`. Turning numbers is not a rewrite: change how it
decides."""

NUMBERS = """Tune today's AI by numbers only. Write `config.json` (an object with only the settings you
change; the full list with comments is `{engine}/crates/ai/src/config.rs`) instead of Rust code. Pick one
clear hypothesis about how today's AI should play differently."""

GUIDE = """# Write an AI for AoeWorld

AoeWorld is a large real-time strategy game in the style of Age of Empires II. You write the AI of one
realm. It is judged by one thing: does it win games against other AIs, first in duels, then in games of
4, 8 and 20 realms on real landscapes with hills, rivers and forests. A realm is out when it has no
Villager, no soldier and no building that trains units. Games stop after 120 to 150 minutes of game time;
realms still standing then share the place, so an AI that never finishes anybody never wins.

## Your brief: {title}

{brief}

Be bold and be different. Copies of known AIs and pure number changes are thrown away. A clear plan
carried through to the enemy's last building beats a clever detail.

## What you write

- `src/ai.rs`, with `pub fn new() -> impl Player`, and any further modules under `src/ai/`. The file there
  now is an example that shows how to read the world and give orders. It plays badly. Replace it.
- `card.json`: `{{"name": "short name in plain words", "idea": "two or three plain sentences: what it does
  differently and why that should win", "decision_hz": 2.0}}` (0.2 to 4 decisions per second of game time).
- `NOTES.md`, last: at most 15 lines on what you learnt about the game that the next author should know.

The only crates are `aoe-sdk` and `aoe-ai` (today's AI) and the standard library. No files, network, clocks, threads, unsafe
or printing to standard output; `eprintln!` is shown to you after a game. An AI sees only what its realm
sees. Decide deterministically. Keep a decision under 10 ms on average even with 500 units: over 25 ms the AI
is dropped, and one answer that takes more than 30 seconds, or a panic, loses the game at once. At most 100 orders per second of game time
are accepted, so command groups and prefer standing orders.

## The interface

Read `{engine}/crates/sdk/src`: `bot/program.rs` (Player, Orders), `query.rs`, `query/sites.rs`, `world.rs`
and `world/` (everything you can ask the world), `orders.rs` (every order), `events.rs`, `model.rs`, `rules.rs` and `rules/`
(costs, counters, training, technologies). Rules of the game: `{engine}/docs` (`economy.md`, `military.md`, `garrison.md`,
`economy/steward.md`, `hierarchy/spec.md` where present). The game runs 10 ticks a second (`world.tick_hz()`).
Every order gets a verdict event by its number; watch refusals, they are the usual reason why nothing happens.
Common traps: a building site that is refused again and again; Villagers that stay idle; no houses;
farms forgotten when berries and animals run out; armies that walk home; a last enemy building never found.

## Your tools

Run these from this directory, exactly as written; each waits for a free machine slot and prints its answer:

- `{tool} check` compiles and prints errors.
- `{tool} play [opponent] [duel|ffa4]` compiles and plays one real game (default opponent `reference`, today's
  AI; also `example` or any id from `LESSONS.md`) and prints the story of the game for you and the best
  other realm. You have {plays} games. Use them: look at where the story goes wrong, fix that, play again.
- `{tool} wait` when a tool says that it is still waiting.

You have about {minutes} minutes. Get a simple version of your whole plan playing early, then improve it. Stop
when it beats today's AI reliably or when your games are used up. Leave the last version compiling.
{extra}"""
