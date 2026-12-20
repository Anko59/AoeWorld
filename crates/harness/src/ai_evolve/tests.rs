use super::record::{registry_module, valid_name};

#[test]
fn names_are_plain_identifiers() {
    assert!(valid_name("rush_2"));
    for bad in ["", "default", "mod", "Rush", "2rush", "a-b", "a/b"] {
        assert!(!valid_name(bad), "{bad}");
    }
}

#[test]
fn the_registry_module_lists_every_candidate() {
    let text = registry_module(&["a".into(), "b".into()]);
    assert!(text.contains("mod a;") && text.contains("mod b;"));
    assert!(text.contains(r#"&[("a", &a::CANDIDATE), ("b", &b::CANDIDATE), ]"#));
    assert!(registry_module(&[]).contains("&[];"));
}
