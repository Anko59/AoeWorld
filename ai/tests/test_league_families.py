"""When a descendant is still of its founder's family, and when it founds its own."""
from types import SimpleNamespace

import pytest
from test_league import card, root  # noqa: F401 (a fixture)

from league import games, league, service, store
from league.authors import lineage


def marks(**parts):
    """Code as its marks: so many of each named source."""
    return {f"{name}-{i}" for name, count in parts.items() for i in range(count)}


def grow(known, code, name, own, previous=None, parents=()):
    code[name] = own
    fresh = dict(card(name), parents=list(parents))
    if previous:
        fresh["previous"] = previous
    lineage.found(fresh, own, known, code.get)
    known[name] = fresh
    return fresh


def founder():
    known, code = {}, {}
    grow(known, code, "a", marks(a=100))
    return known, code


def test_many_small_steps_found_a_family_like_one_large_one():
    known, code = founder()
    for name, left, before in (("b", 90, "a"), ("c", 80, "b"), ("d", 74, "c")):
        grow(known, code, name, marks(a=left, **{name: 100 - left}), parents=[before])
    assert [known[n]["family"] for n in "abcd"] == ["a", "a", "a", "d"]
    assert games.ancestors(known, "c") == ["a"] and games.ancestors(known, "d") == ["d"]


def test_a_later_version_is_of_the_family_without_being_declared():
    known, code = founder()
    later = grow(known, code, "a2", marks(a=90, new=10), previous="a")
    assert later["family"] == "a" and games.ancestors(known, "a2") == ["a"]


def test_a_new_founders_line_is_not_pulled_back_by_an_old_declaration():
    known, code = founder()
    grow(known, code, "b", marks(a=50, b=50), parents=["a"])
    later = grow(known, code, "b2", marks(a=50, b=48, more=2), previous="b", parents=["a", "b"])
    assert known["b"]["roots"] == ["b"] and later["roots"] == ["b"] and later["family"] == "b"


def test_a_merge_without_code_of_its_own_belongs_to_both_lines():
    known, code = founder()
    grow(known, code, "z", marks(z=100))
    assert set(grow(known, code, "both", marks(a=50, z=50), parents=["a", "z"])["roots"]) == {"a", "z"}
    assert grow(known, code, "own", marks(a=30, z=30, own=40), parents=["a", "z"])["roots"] == ["own"]


def test_the_league_gives_older_ais_their_founders_once(root):  # noqa: F811
    text = {"old": "\n".join(f"fn routine{i}() {{ let n = {i}; }}" for i in range(120)),
            "far": "\n".join(f"fn another{i}() {{ let m = {i}; }}" for i in range(120))}
    for name, created, parents, source in (("old", "1", [], "old"), ("near", "2", ["old"], "old"), ("far", "3", ["near"], "far")):
        store.save(dict(card(name, created), parents=parents, family="old"))
        (store.CANDIDATES / name / "src").mkdir()
        (store.CANDIDATES / name / "src/ai.rs").write_text(text[source])
    cards = league.League().cards
    assert [cards[n]["roots"] for n in ("old", "near", "far")] == [["old"], ["old"], ["far"]]
    assert store.candidates()["far"]["family"] == "far"


@pytest.mark.parametrize("code, state", [("let a = 1; // the same", "duplicate"), ("let /* a\nname */ a = 1;", "duplicate"), ("let a = people();", "trial")])
def test_only_the_same_program_is_a_duplicate_not_the_same_orders_without_civilisations(tmp_path, monkeypatch, code, state):
    monkeypatch.setattr(store, "CANDIDATES", tmp_path)
    for name, text in (("old", "let a = 1;"), ("new", code)):
        (tmp_path / name / "src").mkdir(parents=True)
        (tmp_path / name / "src" / "ai.rs").write_text(text)
    cards = {name: {"id": name, "name": name, "orders_hash": "same"} for name in ("old", "new")}
    said = []
    judge = SimpleNamespace(league=SimpleNamespace(cards=cards, set=lambda _, state, why: said.append(state)))
    service.Service.compare_orders(judge, cards["new"], "same", None)
    assert said == [state]
