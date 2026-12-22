"""python3 -m league install | probe | start | status | table | pause | resume | stop | set workers=N beside=N authors=N round=N

start    run it in the background from now on, also after a restart of the machine or a crash
install <aoe-harness>  copy this harness, its source and the league into the league's directory
probe    record the fixed games that show whether two AIs give the same orders
pause    end all running games at once and start nothing until `resume`"""

import os
import subprocess
import sys
from pathlib import Path

from . import engine, store


def status():
    settings, now = store.control(), store.read(store.RESULTS / "status.json", {})
    print(f"asked for: {settings}")
    for key, value in now.items():
        if key not in ("running", "authors"):
            print(f"{key}: {value}")
    for author in now.get("authors", []):
        print(f"  writing: {author['model']} on '{author['brief']}'")
    for game in now.get("running", []):
        print(f"  playing: {game['stage']} on {game['map']}: {', '.join(game['ais'])}")


def table():
    from .league import League

    league = League()
    for name, (points, error) in sorted(league.ratings.items(), key=lambda kv: -kv[1][0]):
        card, count = league.cards[name], league.counts[name]
        cost = card.get("cost", {}).get("cpu_us_per_decision", 0)
        print(f"{points:5.0f} +-{error:4.0f} {count['games']:4} games {count['wins']:3} won {cost:7} us "
              f"{card['author']['model']:18} {card['state']:8} {name}: {card['name']} ({card['why']})")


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
        for arena in store.read(store.ROOT / "arenas.json")["duel"][:2]:
            engine.record(arena)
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
    elif words[0] == "table":
        table()
    elif words[0] == "status":
        status()
    else:
        sys.exit(__doc__)


main()
