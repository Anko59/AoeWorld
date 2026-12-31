"""Declared sources and measured code ancestry, independent of author prompts."""

import hashlib
import re
from functools import lru_cache

from .. import build, store


def declared(names):
    if not isinstance(names, list):
        return []
    return list(dict.fromkeys(n for n in names if isinstance(n, str) and len(n) <= 128 and re.fullmatch(r"[a-zA-Z0-9_-]+", n)
                              and (store.CANDIDATES / n / "candidate.json").is_file()))


def fingerprint(source):
    # Winnow token windows, so rearranged modules, formatting and file moves do not hide shared bodies.
    marks = set()
    for path in build.sources(source):
        text = re.sub(r"//[^\n]*|/\*.*?\*/", "", path.read_text(errors="replace"), flags=re.S)
        tokens = re.findall(r"\w+|[^\s\w]", text)
        for i in range(len(tokens) - 23):
            key = hashlib.blake2b(" ".join(tokens[i:i+24]).encode(), digest_size=8).digest()
            if key[0] < 16:
                marks.add(key)
    return marks


@lru_cache(maxsize=1024)
def archived(name, root):
    return fingerprint(root / name / "src")


def identify(card, source):
    old = card["job_id"] = card["id"]
    card["id"] = "entry_" + old.removesuffix("_open") + "__" + (store.slug(card["name"]) or "entry")
    known = store.candidates()
    relate(card, source, known)
    found(card, fingerprint(source), known)


KIN = 0.75  # an AI is of a family while at least this share of its own code is the founder's


def found(card, own, known, code=lambda name: archived(name, store.CANDIDATES)):
    """Writes the founders an AI goes back to into its `roots`. Once more than a quarter of its code is no founder's of
    its line any more, it is a founder itself. Measured against founders, not parents: small steps add up like a large one.
    The author's previous version belongs to the line whether or not it was declared."""
    from ..games import ancestors

    line = [n for n in dict.fromkeys([card.get("previous"), *card.get("parents", [])]) if n in known and n not in ("reference", card["id"])]
    first = list(dict.fromkeys(root for n in line for root in ancestors(known, n)))
    held = {n: len(own & code(n)) / len(own) if own else 0 for n in first}
    first.sort(key=lambda n: -held[n])
    close = [n for n in first if held[n] >= KIN]
    if not own or (first and not close and len(own & set().union(*map(code, first))) >= KIN * len(own)):
        close = first  # nothing to measure, or a merge of several lines with little of its own: of all of them
    card["roots"] = close or [card["id"]]
    card["family"] = known[close[0]]["family"] if close else card["id"] if first else card.get("family", card["id"])


def settle(cards):
    """Gives AIs from before this rule their founders, the oldest first."""
    for card in sorted(cards.values(), key=lambda c: (c.get("created", ""), c["id"])):
        if "roots" not in card and card["kind"] != "reference":
            found(card, archived(card["id"], store.CANDIDATES), cards)
            store.save(card)


def relate(card, source, known):
    own = fingerprint(source)
    measured = {}
    for name in sorted(known):
        other = archived(name, store.CANDIDATES)
        shared = len(own & other)
        if (own and own == other) or (shared >= 12 and shared >= 0.5 * min(len(own), len(other))):
            measured[name] = round(shared / len(own | other), 4)
    card["similarity"] = measured
    parents(card, card["parents"])


def parents(card, named):
    """Only add a silent near-copy of the single closest program, preferring a declared tie."""
    measured = card["similarity"]
    card["from"] = list(dict.fromkeys(n for n in named if n in measured))
    card["parents"] = card["from"].copy()
    if measured:
        closest = min(measured, key=lambda n: (-measured[n], n not in card["from"], n))
        if measured[closest] >= 0.90 and closest not in card["from"]:
            card["parents"].append(closest)


def resolve(rows, cards):
    """Keep immutable game IDs while attributing submitted programs to their final IDs."""
    names = {c["job_id"]: c["id"] for c in cards.values() if "job_id" in c}
    for row in rows:
        counts = row.get("counts")
        if counts and counts["mine"] in names:
            old = counts["mine"]
            counts["mine"] = names[old]
            row["seats"] = [names[old] if seat == old else seat for seat in row["seats"]]
