"""What each mutator is asked for: to make a better AI out of one that exists, to join two, or to write one from scratch."""

from .. import rating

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
    ("a town that holds", "Be the neighbour nobody can take in the first two hours, and grow all the while. Soldiers in time, towers where attacks come from, walls that close the gaps between trees, water and cliffs, Villagers and archers who shoot from inside, repair, and a counter-attack on whoever broke his army on you."),
    ("early conqueror", "One strong mixed army as early as the economy can carry it, about 500 soldiers' worth, kept together, with something that breaks buildings, reinforced without pause. From minute 40 on take one neighbour after the other to the last building, nearest and weakest first, and settle the land."),
    ("fast imperial", "Turtle behind walls and one Castle with the smallest army that survives, reach the Imperial Age far before anyone else, and end the game with its best units and upgrades."),
]

REFERENCE = [
    ("the old AI, new army command", "Build on the old AI (crate `aoe-ai`, class `aoe_ai::Brain` with `aoe_ai::program::BrainPlayer`) and replace how it commits and marches its army by your own implementation of `aoe_ai::Candidate`. The economy stays. Your army must actually fight and finish realms."),
    ("the old AI, poor starts", "Build on the old AI (crate `aoe-ai`, `aoe_ai::program::BrainPlayer`) and make it live on a terrible start: little wood, no gold near, steep ground, an enemy next door. See early what is missing, move or found a second town where it is, trade at the Market, take shelter and come out again. It must lose nothing on a good start."),
    ("the old AI, a bigger economy", "Build on the old AI (crate `aoe-ai`, `aoe_ai::program::BrainPlayer`) and own its economy: no idle Villagers, no stock lying unspent, new towns and Stewards in time, the next age as soon as it pays. Its soldiers stay the old AI's, but there are twice as many of them by minute 30."),
    ("the old AI, finishing realms", "Build on the old AI (crate `aoe-ai`, `aoe_ai::program::BrainPlayer`) and make it finish what it starts: pick the weakest neighbour, keep reinforcing one attack, find and destroy the last building, take the land, go for the next one. In a game of 20 realms the winner is who grows by it."),
    ("the old AI, war council", "Wrap the old AI (`aoe_ai::program::BrainPlayer`) in your own player that owns all soldiers: filter or replace its military orders and command the army yourself with a clearly different idea of war, while it runs the economy."),
]

TRIAL = """This is a short first job. Build on the old AI (crate `aoe-ai`, `aoe_ai::program::BrainPlayer`): wrap it in your
own player in `src/ai.rs` and improve one thing you can see it do badly in a game. Get it to say READY with
`tool check` early; a small change that works is what counts."""

def lighter(card):
    """What the brief for an AI adds that is no light one."""
    if card.get("weight", "light") == "light":
        return ""
    return (f"\nIt also thinks long: 199 of it need {rating.share(card):.0%} of a processor thread, a light AI at most a quarter. Give it "
            "the same play for less: ask the world once per decision and pass the answer on, look at far things seldom, build no table twice.")


HEAVY = """
This one may think: up to 12 ms a decision at two decisions a second, thirty times as long as the old AI. Such an AI is for
games with few of them, and it only lives if it is clearly stronger than all that think less, so spend the time where it wins:
try out plans before you choose one, reckon a fight before you go into it, plan the economy minutes ahead, place every group on its own.
The check says what a decision takes; twice as many units take longer."""

IMPROVE = """Take the AI in `parent/` (already copied to `src/`) and make a clearly better one out of it. First find out
why it loses: `parent/games.txt` tells its last lost games, `tool losses` more of them. Then change what loses
them: how it decides, what it never does, what it wastes. Keep what wins. Turning a few numbers is not enough."""

COMBINE = """Make one AI out of two. `parent/` (already copied to `src/`) and `second/` each do something well. Find
out what, from their code and their games (`games.txt` in both), and build one player that does both: for example
the economy of one with the war of the other. It must be better than either."""

PLAY = """- `{tool} play [opponent] [duel|ffa4|ffa8|ffa20]` compiles and plays one real game and prints its story for you and the best other realm. Best ask without an opponent:
  the league then sets map and opponents, 8 realms unless you say another size, and **the game counts**: for the AIs you meet, and for yours if the program that
  played is the one you hand in. So play your last version too. With an opponent, any id from `LESSONS.md`, you study one weakness and
  it counts for nobody; at most three such games. You have {plays} games, three of them may be large (ffa20, 90 minutes). Look at where it goes wrong, fix that, play again.
"""
STOP = "Stop when it clearly does better than the others or when your games are used up."

NO_PLAY = """- There are no practice games. When you hand in a version that `check` calls READY, it goes into the ranked games at once, against
  the best others on large maps. So find out before you write why AIs win and lose: take the ranked games of the AI you start from
  and of the best three, those they lost above all, and ask them with `query` and `state`.
"""
NO_STOP = "Stop when your plan is complete, `check` says READY and its ten minutes show that it does what you meant."

GUIDE = """# Make a better AI for AoeWorld

AoeWorld is a large real-time strategy game in the style of Age of Empires II. You are a mutator: you make
the AI of one realm. It is judged by one thing: how it does against many other AIs at once, all against all, on large
real landscapes with hills, rivers and forests. Every AI plays every start of a map, the poor ones too, so it
must get something out of a bad place. A realm is out when it has no
Villager, no soldier and no building that trains units. Its *fitness* counts: who conquers all the others has 1.
Most games stop before that, after 60 to 150 minutes; then it is the square root of a realm's share of the strength of
all realms (soldiers by their cost and health, 50 a Villager). A realm that fell, or is nearly beaten, has half of what that root was
on average over the whole game: long and strong counts, falling never pays. So grow, take from others, and be strong at the end.

The first two hours decide. Half of all realms are out after 90 minutes, and who has the stronger army after 60 mostly wins. People who
play against these AIs roll up base after base with a few hundred soldiers: no walls, few towers, nobody inside the buildings, too few
soldiers, stock lying unspent. A good AI has an army in time, a town that defends itself, and makes every attack on it cost the attacker more.

## Your brief: {title}

{brief}

You work together with the other mutators, some of them other models: the aim is the best AI for the game,
whoever writes it. All AIs are open: their code is in `{candidates}/<id>/src`, take what is good. `NOTEBOOK.md` is
what all have learnt so far; read it first and add to it as soon as you know something the others do not.

Be bold. Copies of known AIs and pure number changes are thrown away. A clear plan
carried through to the enemy's last building beats a clever detail.

## What you write

- `src/ai.rs`, with `pub fn new() -> impl Player`, and any further modules under `src/ai/`. What is there now is
  the AI you start from, or, for a brief from scratch, an example that plays badly: replace it.
- `card.json`: `{{"name": "short name in plain words", "idea": "two or three plain sentences: what it does
  differently and why that should win", "decision_hz": 2.0}}` (0.2 to 4 decisions per second of game time).
- `NOTES.md`, last: at most 15 lines on what you learnt about the game that the next mutator should know.

The only crates are `aoe-sdk` and `aoe-ai` (the old AI) and the standard library. No files, network, clocks, threads, unsafe
or printing to standard output; `eprintln!` is shown to you after a game. An AI sees only what its realm
sees. Decide deterministically. Thinking time counts, taken from large games at two decisions a second
(half as many may take twice as long): up to 0.6 ms a decision an AI is light, up to 1.2 ms middle, above that heavy. More than 25 ms for one decision, however few there are, and it is out. An AI is
judged against those that think no more than it does, so a heavier one must be stronger than the lighter ones; of two that play alike and as well, the lighter one stays. The old AI takes 0.4 ms. One answer that takes more than 30 seconds, or a panic, loses the game at once. At most 100 orders per second of game time
are accepted, so command groups and prefer standing orders.

## The interface

Read `{engine}/crates/sdk/src`: `bot/program.rs` (Player, Orders), `query.rs`, `query/sites.rs`, `world.rs`
and `world/` (everything you can ask the world), `orders.rs` (every order), `events.rs`, `model.rs`, `rules.rs` and `rules/`
(costs, counters, training, technologies). `{engine}/docs/ai-completeness.md` lists every order and what an AI cannot see.
Your realm can have any civilisation: ask `world.civilisation()`. Rules of the game: `{engine}/docs` (`economy.md`, `military.md`, `garrison.md`,
`economy/steward.md`, `hierarchy/spec.md` where present). The game runs 10 ticks a second (`world.tick_hz()`).
Every order gets a verdict event by its number; watch refusals, they are the usual reason why nothing happens.
Common traps: a building site that is refused again and again; Villagers that stay idle; no houses;
farms forgotten when berries and animals run out; armies that walk home; a last enemy building never found.

## Your tools

Run these from this directory, exactly as written; each waits for a free machine slot and prints its answer:
(A shell may be open to you for nothing but this tool: one plain call each time, no pipes or `;`. Any other command
is then refused, which says nothing about the tool; look at files with your reading tools.)

- `{tool} check` compiles, tries the AI on recorded games and, if this version has not been in a game yet, plays ten minutes of one. It tells at once
  whether the AI compiles, crashes, is too slow or does nothing. As often as you like; run it before you finish.
{play}- `{tool} games [id]` lists the games you can ask, of one AI or of all, your own too.
- `{tool} query <game> "SELECT ..."` asks one of them anything (SQLite, read only, 200 rows an answer). This is how you find out *why*:
  do it after every game. A tick is a tenth of a second, a minute 600 ticks; `player` is the realm's number; x and y are tiles. Tables:
  `realm_of` (player, ai, place, fitness); `orders` (tick, player, name, result, units, unit, target, x, y, body): every order, for how many
  units, and `Accepted` or why not; `events` (tick, player, what, kind, id, x, y, by, by_id, by_kind), `what` being start, trained, founded, built, lost,
  removed, converted, captured, taken, age, researched or out, and `by` who did it (for converted and captured whose it was; its old realm has `taken`); every minute `realms` (minute, player, alive, age, food, wood, gold, stone,
  population, housing, villagers, idle, idle_seconds, soldiers, income), `units` (minute, player, id, kind, task, x, y, hp, max_hp, target, inside),
  `buildings` (minute, player, id, kind, x, y, hp, max_hp, done, garrison, queue) and `seen` (minute, player, owner, kind, count, x, y), what a realm sees of
  others; `fights` (fight, start, end, x, y, reach, player, soldiers, lost, kinds): losses near each other in place and time are one fight, with a row for each side, its first and last
  tick and the soldiers it had there at the full minute before; `refused` (player, name, result, orders, first_minute, last_minute).
- `{tool} state <game> <minute> <realm>` shows one realm at one minute: stock, units and what they do, buildings, what it sees, its orders and losses.
- `{tool} losses [id]` tells the last lost games of any AI.
- `{tool} notes` prints the shared notebook as it is now; `{tool} note "..."` adds to it: what worked, what failed
  and why, a piece of code others can reuse and where it is. One fact each, at most 1000 characters.
- `{tool} wait` when a tool says that it is still waiting; again until it answers. Never finish while a request still runs:
  an AI whose check you did not see say READY may not even compile, and is thrown out then.

Keep what you build or lay aside in `tmp/` of your directory, never in /tmp: that is memory here. You have about {minutes} minutes. Get a simple version of your whole plan through `check` early, then improve it.
{stop} Leave the last version compiling.
{extra}"""
