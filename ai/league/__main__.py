"""python3 -m league install | probe | start | status | table | compare | pause | resume | stop | set workers=N beside=N mutators=N round=N

start    run it in the background from now on, also after a restart of the machine or a crash
install <aoe-harness>  copy this harness, its source and the league into the league's directory
probe    record the fixed games that show whether two AIs give the same orders (`start` does it when needed)
allow "<model>" <usd>  let a model that costs money spend this much in all, from the next job on; 0 ends it at once
compare  each AI against today's AI from the very same starts, with uncertainty
final N [games] [until]  from now on only the N best AIs and today's play ranked games, to prove who is stronger;
         its fixed end, such as 75 2026-12-25T05:00:00Z, is for the page: pause it yourself then
pause    end all running games at once and start nothing until `resume`"""

import os
import subprocess
import sys
from pathlib import Path

from . import engine, games, rating, store


def status():
    settings, now = store.control(), store.read(store.RESULTS / "status.json", {})
    print(f"asked for: {settings}")
    for key, value in now.items():
        if key not in ("running", "mutators", "waiting", "costs"):
            print(f"{key}: {value}")
    for one in now.get("mutators", []):
        print(f"  mutator {one['name']}: {one['doing']}, {one['job']} '{one['brief']}', minute {one['minutes']} of "
              f"{one['of_minutes']}, {one['practice_games']} games, ${one['usd']:.2f}")
    for card in now.get("waiting", []):
        print(f"  candidate {card['id']}: {card['why']}")
    for game in now.get("running", []):
        print(f"  {game['purpose']}: {game['stage']} on {game['map']}, {game['minutes']} minutes, {game['memory_mb']} MB{', frozen' if game['frozen'] else ''}: {', '.join(game['ais'])}")
    for cost in now.get("costs", []):
        cap = "subscription" if cost["cap_usd"] is None else f"${cost['usd']:.2f} of ${cost['cap_usd']:.2f}"
        print(f"  {cost['name']}: {cap}{'' if cost['on'] else ', off'}")


def table():
    from .league import League

    league = League()
    for name, (points, error) in sorted(league.ratings.items(), key=lambda kv: -kv[1][0]):
        card, count = league.cards[name], league.counts[name]
        cost = card.get("cost", {}).get("cpu_us_per_decision", 0)
        print(f"{points:5.0f} +-{error:4.0f} {count['games']:4} games {count['wins']:3} won {cost:7} us {card.get('weight', ''):6} "
              f"{card['author']['model']:18} {card['state']:8} {name}: {card['name']} ({card['why']})")
        if start := league.starts.get(name):
            print(f"        starts: best {start['best']['score']:.2f} ({start['best']['map']}), typical {start['typical']:.2f}, "
                  f"worst {start['worst']['score']:.2f} ({start['worst']['map']}), lead from the same start {start['lead']:+.2f}")


def compare():
    """Is an AI stronger than today's? Each against today's AI on the very same starts."""
    from .league import RANKED, League

    league, final = League(), store.read(store.ROOT / "final.json")
    rows = [g for g in league.games if g["stage"] == RANKED]
    if final:
        rows = [g for g in rows if g["began_at"] >= final["since"]]
        print(f"Only games since {final['since']}, when the best of {final['chosen_from']} AIs were chosen: {final['ratings_then']}")
    ends = {g["id"]: games.stored(g["id"])["result"]["series"][-1]["seats"] for g in rows}
    second = lambda game, index: rating.clearly_ahead(game, index, ends[game["id"]])
    for title, bad, score in (
        ("All starts:", False, None), ("Only the worst third of the starts:", True, None),
        ("Second reading, twice the soldiers and Villagers is ahead, all starts:", False, second),
        ("Second reading, the worst third of the starts:", True, second),
    ):
        print(title)
        for name, row in sorted(rating.versus(rows, bad=bad, score=score).items(), key=lambda kv: -kv[1]["lead"]):
            low, high = row["range"]
            sure = "too few maps for a range" if low is None else f"95 % range {low:+.2f} to {high:+.2f}"
            print(f"  {row['lead']:+.2f} ({row['own']:.2f} against {row['anchor']:.2f}; {sure}; {row['starts']} starts on "
                  f"{row['maps']} maps)  {league.cards[name]['name']}")


UNIT = """[Unit]
Description=AoeWorld AI league

[Service]
ExecStart=/usr/bin/python3 -u -m league run
WorkingDirectory={code}
Environment=PATH={path} AOE_LEAGUE_ROOT={root}
Restart=always
RestartSec=10
# It gives way to everything else on the machine.
Nice=15
CPUWeight=20
IOWeight=20
MemoryMax=8G
OOMScoreAdjust=600
# Out of memory, one mutator may die; the league and its games go on.
OOMPolicy=continue

[Install]
WantedBy=default.target
"""


def start():
    store.set_control(state="run")
    home = Path.home() / ".config" / "systemd" / "user"
    home.mkdir(parents=True, exist_ok=True)
    unit = UNIT.format(code=store.ROOT / "code", path=os.environ["PATH"], root=store.ROOT)
    (home / "aoe-league.service").write_text(unit)
    subprocess.run(["systemctl", "--user", "daemon-reload"], check=True)
    subprocess.run(["systemctl", "--user", "enable", "--now", "aoe-league"], check=True)


def main():
    words = sys.argv[1:] or ["status"]
    if words[0] == "run":
        from .service import main as serve

        serve()
    elif words[0] == "install":
        engine.install(words[1])
    elif words[0] == "probe":
        engine.probes()
    elif words[0] == "start":
        start()
    elif words[0] in ("pause", "resume"):
        store.set_control(state={"resume": "run"}.get(words[0], words[0]))
        status()
    elif words[0] == "stop":
        store.set_control(state="stop")
        subprocess.run(["systemctl", "--user", "disable", "--now", "aoe-league"], check=True)
    elif words[0] == "set":
        store.set_control(**{k: int(v) for k, v in (word.split("=") for word in words[1:])})
        status()
    elif words[0] == "allow":
        from .mutators import allow

        allow(words[1], float(words[2]))
        status()
    elif words[0] == "table":
        table()
    elif words[0] == "final":
        from .league import League

        print(League().final(int(words[1]), int(words[2]) if len(words) > 2 else None, words[3] if len(words) > 3 else None))
    elif words[0] == "compare":
        compare()
    elif words[0] == "status":
        status()
    else:
        sys.exit(__doc__)


main()
