//! The crowd itself: more men on a tile than bodies fit there.
use super::*;

/// Sends `men` as one line to a place 40 tiles east; they have three times the walk's time.
fn sent_east(w: &mut GameWorld, men: &[EntityId]) -> Result<(), String> {
    let goal = center(140, 100);
    w.issue_formation_move(PlayerId(0), men, Formation::Line, goal, false, false)
        .unwrap();
    all_arrive(w, men, goal, 180)
}

/// The men who march stand among comrades who stay.
#[test]
fn a_company_leaves_comrades_at_rest_on_its_tile() {
    let mut w = wide_world();
    let all = crowd(&mut w, (100, 100), 200);
    let men: Vec<_> = all.into_iter().step_by(4).collect();
    assert_eq!(sent_east(&mut w, &men), Ok(()));
}

/// An overfull tile of comrades at rest is not a wall for those who come from behind it.
#[test]
fn a_company_passes_a_pile_of_comrades_at_rest() {
    let mut w = wide_world();
    for y in 97..104 {
        crowd(&mut w, (106, y), 60);
    }
    let men: Vec<_> = (0..50)
        .flat_map(|n| crowd(&mut w, (95 + n % 5, 95 + n / 5), 1))
        .collect();
    assert_eq!(sent_east(&mut w, &men), Ok(()));
}
