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
    found(card, fingerprint(source), known, lambda name: archived(name, store.CANDIDATES))


KIN = 0.75  # an AI is of a family while at least this share of its own code is the founder's


def found(card, own, known, code):
    """A descendant founds a family once more than a quarter of its code is no founder's of its line any more.
    Measured against the founders, not the parent: many small steps count like one large one."""
    from ..games import ancestors

    card.pop("founds", None)
    first = [n for n in ancestors({**known, card["id"]: card}, card["id"]) if n != card["id"]]
    if own and first and all(len(own & code(n)) < KIN * len(own) for n in first):
        card["founds"] = True
    card["family"] = known[first[0]]["family"] if first and "founds" not in card else card["id"]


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
