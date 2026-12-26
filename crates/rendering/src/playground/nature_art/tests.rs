use super::ByUnitId;
use crate::frame_cost::{self, Counter};

/// A recipe that knows its id and its place in the list.
type Recipe = (i32, usize);

fn list(ids: &[i32]) -> ByUnitId<Recipe> {
    let mut list = ByUnitId::default();
    for (place, &id) in ids.iter().enumerate() {
        list.insert(id, (id, place));
    }
    list
}

/// The search the index replaces: the first recipe of that id, and how many
/// recipes it reads on the way.
fn walk(list: &ByUnitId<Recipe>, id: i32) -> (Option<&Recipe>, u64) {
    let mut read = 0;
    let found = list.iter().find(|recipe| {
        read += 1;
        recipe.0 == id
    });
    (found, read)
}

fn reads() -> u64 {
    frame_cost::take()[Counter::NatureArtEntries as usize]
}

/// Ids as the DAT file has them: in no order, with wide gaps.
const IDS: [i32; 12] = [59, 0, 349, 2743, 264, 455, 456, 1, 1363, 1362, 66, 2742];

#[test]
fn every_id_finds_the_recipe_a_walk_of_the_list_finds() {
    let backwards: Vec<i32> = IDS.iter().rev().copied().collect();
    let repeated = [&IDS[..], &backwards[..]].concat();
    for ids in [&[][..], &IDS[..1], &IDS[..], &backwards[..], &repeated[..]] {
        let list = list(ids);
        for id in -2..=2_745 {
            assert_eq!(list.get(id), walk(&list, id).0, "unit {id} of {ids:?}");
        }
    }
}

#[test]
fn a_look_up_reads_one_recipe_where_a_walk_reads_all_before_it() {
    let strangers = 10_000..10_100;
    let short = list(&IDS);
    let long = list(&Vec::from_iter(strangers.chain(IDS)));
    let cost = |list: &ByUnitId<Recipe>| {
        reads();
        let walked: u64 = IDS.iter().map(|&id| walk(list, id).1).sum();
        assert!(IDS.iter().all(|&id| list.get(id).is_some()));
        (walked, reads())
    };
    // The walk reads 1 + 2 + ... + 12 recipes, then a hundred more each time.
    assert_eq!(cost(&short), (78, 12));
    assert_eq!(cost(&long), (78 + 12 * 100, 12));
}
