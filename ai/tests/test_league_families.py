"""When a descendant is still of its founder's family, and when it founds its own."""
from test_league import card

from league import games
from league.authors import lineage


def line(shares):
    """A founder of 100 marks and its descendants, each holding so many of them beside new ones."""
    code, known, last = {"founder": set(range(100))}, {"founder": card("founder")}, "founder"
    known["founder"]["family"] = "founder"
    for step, share in enumerate(shares):
        name = f"child{step}"
        code[name] = set(range(share)) | {f"{name}-{i}" for i in range(100 - share)}
        fresh = dict(card(name), parents=[last])
        lineage.found(fresh, code[name], known, code.get)
        known[name], last = fresh, name
    return known


def test_many_small_steps_found_a_family_like_one_large_one():
    known = line([90, 80, 74])
    assert [known[n]["family"] for n in ("child0", "child1", "child2")] == ["founder", "founder", "child2"]
    assert games.ancestors(known, "child1") == ["founder"]
    assert games.ancestors(known, "child2") == ["child2"], "it may ally with its forebears"
    assert line([20])["child0"].get("founds")


def test_descendants_of_a_new_founder_are_its_family():
    known = line([50])
    later = dict(card("later"), parents=["child0"])
    code = {"founder": set(range(100)), "child0": set(range(50)) | {f"child0-{i}" for i in range(50)}}
    lineage.found(later, code["child0"] | {"one more"}, known, code.get)
    assert later["family"] == "child0" and "founds" not in later
    assert games.ancestors({**known, "later": later}, "later") == ["child0"]


def test_an_ai_from_nothing_is_its_own_family():
    fresh = dict(card("fresh"), parents=["reference"])
    lineage.found(fresh, {1, 2}, {"reference": card("reference")}, lambda _: set())
    assert fresh["family"] == "fresh" and "founds" not in fresh
