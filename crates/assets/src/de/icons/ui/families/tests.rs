use super::*;

#[test]
fn an_unknown_hud_style_is_refused() {
    let json = br#"{"civilization_list":[{"internal_name":"X","hud_style":"CivMars"}]}"#;
    assert!(family_map(json).is_err());
    let json = br#"{"civilization_list":[{"internal_name":"X","hud_style":"West"}]}"#;
    assert!(family_map(json).is_err());
}
