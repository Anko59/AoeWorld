//! What people call the families of AIs.
use super::read::{Candidate, clean};
use std::collections::{BTreeMap, BTreeSet};

/// A family that began with one AI carries the id of that AI. People read its name; the second
/// family of the same name gets a number.
pub(super) fn name(candidates: &mut BTreeMap<String, Candidate>, user: &str) {
    let ids: BTreeSet<_> = candidates.values().map(|one| one.family.clone()).collect();
    let mut founders: Vec<_> = (ids.iter())
        .filter_map(|id| candidates.get(id))
        .map(|one| (one.created.clone(), one.id.clone(), one.name.clone()))
        .filter(|(_, _, name)| !name.is_empty())
        .collect();
    founders.sort();
    let mut names = BTreeMap::new();
    let mut taken = ids;
    for (_, id, name) in founders {
        let mut free = name.clone();
        for n in 2.. {
            if taken.insert(free.clone()) {
                break;
            }
            free = format!("{name} {n}");
        }
        names.insert(id, free);
    }
    for one in candidates.values_mut() {
        one.family = match names.get(&one.family) {
            Some(name) => name.clone(),
            None => clean(&one.family, user),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_is_called_after_the_ai_it_began_with() {
        let one = |id: &str, name: &str, family: &str, created: &str| {
            let card = serde_json::json!({
                "id": id, "name": name, "family": family, "created": created
            });
            (id.to_owned(), serde_json::from_value(card).unwrap())
        };
        // The user's name within an id hides nothing: the link of the AI holds it too.
        let mut all = BTreeMap::from([
            one("g_someone_1", "House Call", "g_someone_1", "2026-12-31"),
            one("g_someone_2", "Open House", "g_someone_1", "2027-01-01"),
            one("a", "Gold", "a", "2026-12-30"),
            one("b", "Gold", "b", "2026-12-29"),
            one("c", "Plain", "raiders", "2026-12-28"),
            one("d", "Private", "by someone", "2026-12-28"),
        ]);
        name(&mut all, "someone");
        let families: Vec<_> = all.values().map(|one| one.family.as_str()).collect();
        let expected = [
            "Gold 2",
            "Gold",
            "raiders",
            "by […]",
            "House Call",
            "House Call",
        ];
        assert_eq!(families, expected);
    }
}
