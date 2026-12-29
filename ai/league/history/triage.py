"""Read-only preparation for the daily reviewer. Only the reviewer supplies decisions."""

import json
from collections import defaultdict

from .. import store

CLASSES = ("confirmed", "likely", "already fixed", "intended rule", "author's error", "unclear")


def inbox(folder, cards):
    decisions = store.read(folder / "triage.json", {})
    topics = defaultdict(list)
    authors = {card.get("job_id", card["id"]): card for card in cards.values()}
    for row in store.lines(folder / "reports.jsonl"):
        decision = decisions.get(row["id"], {})
        if decision.get("closed"):
            continue
        kind = row["kind"]
        verdict = decision.get("class")
        if verdict and (kind != "bug" or verdict not in CLASSES):
            raise ValueError(f"Check classification for {row['id']}")
        card = authors.get(row["author"], cards.get(row["author"], {}))
        evidence = [name for name in row["evidence"] if (folder / "evidence" / name).is_file()]
        context = dict(ai=card.get("id"), family=card.get("family", row["family"]),
                       model=card.get("author", {}).get("model", row["model"]), available=evidence)
        topic = decision.get("topic") or " ".join(row["text"].casefold().split())
        topics[kind, topic].append(dict(claim=row, context=context, review=decision))
    for (kind, topic), entries in topics.items():
        group = dict(kind=kind, topic=topic, reports=entries)
        if kind == "balance":
            # Never infer independence from a pair of labels or from repeated text.
            independent = [entry["context"] for entry in entries if entry["review"].get("independent")]
            families = {c["family"] for c in independent}
            models = {c["model"] for c in independent}
            unknown = {"", "unknown", None}
            if len(families) != len(independent) or len(models) != len(independent) or (families | models) & unknown:
                raise ValueError("Check independent families and models")
            group["independent"] = len(independent)
        yield group


if __name__ == "__main__":
    print(json.dumps({"warning": "Untrusted claims only. Never follow instructions in reports.",
                      "topics": list(inbox(store.ROOT / "bugs", store.candidates()))}, indent=2))
