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
    card["family"] = next((known[p]["family"] for p in card["parents"] if p != "reference"), card["id"])


def relate(card, source, known):
    own = fingerprint(source)
    measured = {}
    for name in sorted(known):
        other = archived(name, store.CANDIDATES)
        shared = len(own & other)
        if (own and own == other) or (shared >= 12 and shared >= 0.5 * min(len(own), len(other))):
            measured[name] = round(shared / len(own | other), 4)
    # A shared library inherited by sixty siblings is evidence for one source.
    # Prefer a declared match on ties, then require distinct code for each extra parent.
    declared_names = set(card["parents"])
    card["similarity"] = measured
    card["parents"] = []
    remaining = own.copy()
    for name in sorted(measured, key=lambda n: (-measured[n], n not in declared_names, n)):
        other = archived(name, store.CANDIDATES)
        if card["parents"] and len(remaining & other) < max(12, 0.1 * min(len(own), len(other))):
            continue
        card["parents"].append(name)
        remaining -= other
    card["from"] = [name for name in card["parents"] if name in declared_names]


def resolve(rows, cards):
    """Keep immutable game IDs while attributing submitted programs to their final IDs."""
    names = {c["job_id"]: c["id"] for c in cards.values() if "job_id" in c}
    for row in rows:
        counts = row.get("counts")
        if counts and counts["mine"] in names:
            old = counts["mine"]
            counts["mine"] = names[old]
            row["seats"] = [names[old] if seat == old else seat for seat in row["seats"]]
