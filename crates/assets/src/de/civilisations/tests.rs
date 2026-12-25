use super::takes_icon;

#[test]
fn a_trained_hero_keeps_its_icon_though_managers_are_drawn_with_it() {
    // Cao Cao, Liu Bei and Sun Jian are trained by their civilisations.
    assert!(takes_icon(1954));
    assert!(takes_icon(1966));
    assert!(takes_icon(1978));
    // A hero nobody trains, and the Monk whose icon differs per region, give none.
    assert!(!takes_icon(1669));
    assert!(!takes_icon(125));
    // A unit no manager is drawn with is untouched.
    assert!(takes_icon(4));
}
