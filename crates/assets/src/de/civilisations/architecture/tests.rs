use super::*;

#[test]
fn owner_review_town_center_annexes_follow_the_main_building_architecture() {
    assert_eq!(
        graphic_family(
            "b_asia_town_center_age3_back_x1",
            "b_west_town_center_age2_front_x1"
        )
        .as_deref(),
        Some("b_asia_town_center_age3_front_x1"),
    );
    assert!(graphic_family("b_asia_town_center_age3_back_x1", "b_west_tower_age2_x1").is_none());
}
