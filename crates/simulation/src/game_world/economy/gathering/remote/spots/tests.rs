use super::*;

#[test]
fn a_shorter_haul_must_fit_beside_the_other_cutters() {
    let mut spots = ParkedSpots::default();
    let at = WorldPosition::new(1, 2);
    let far = (at, duty(4, 6));
    spots.replace(None, Some(far));
    spots.replace(None, Some(far));
    assert_eq!(spots.resize(far, 4, 1), None);
    assert_eq!(spots.load(at), 800);
    spots.replace(Some(far), None);
    let near = spots.resize(far, 4, 1).unwrap();
    assert_eq!(near.1, 800);
    assert_eq!(spots.load(at), 800);
    spots.replace(Some(near), None);
    assert_eq!(spots.load(at), 0);
}
