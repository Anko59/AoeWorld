"""One explicitly scheduled world game. Only the running league writes its game ledger."""

from .. import store


def collect(league):
    """The night job publishes a complete result by rename. A restart after add is harmless."""
    added = False
    for path in sorted((store.ROOT / "worlds").glob("world-*/ready.json")):
        row = store.read(path)
        if not row or row["round"] != store.control()["round"] or not set(row["seats"]) <= league.cards.keys():
            continue
        if not any(game["id"] == row["id"] for game in league.games):
            league.add(row)
            added = True
        path.rename(path.with_name("counted.json"))
    return added


def refresh(league):
    """Check for new scores on the ordinary refresh schedule."""
    collect(league)
    return league.refresh()
