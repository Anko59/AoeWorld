use super::*;

#[test]
fn actor_category_link_is_idempotent_and_never_overwrites_other_content() {
    let root = tempfile::tempdir().unwrap();
    let world = root.path().join("world");
    let actors = root.path().join("actors");
    fs::create_dir(&world).unwrap();
    fs::create_dir(&actors).unwrap();
    attach(&world, &actors).unwrap();
    attach(&world, &actors).unwrap();
    assert_eq!(world.join("actors").canonicalize().unwrap(), actors);
    fs::remove_file(world.join("actors")).unwrap();
    fs::write(world.join("actors"), "keep").unwrap();
    assert!(attach(&world, &actors).is_err());
    assert_eq!(fs::read_to_string(world.join("actors")).unwrap(), "keep");
}
