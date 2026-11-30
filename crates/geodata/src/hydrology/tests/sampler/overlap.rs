use super::*;

#[test]
fn overlapping_archives_emit_each_reach_once_and_preserve_downstream_links() {
    let first = TestDirectory::new();
    let second = TestDirectory::new();
    let mut combined = sampler(&first, 4326);
    combined
        .rivers
        .push(river_dataset_with_terminal_connection(&second, true));
    let (pages, _) = combined.pages().unwrap();
    assert_eq!(
        combined.river_reaches.keys().copied().collect::<Vec<_>>(),
        [10, 20, 30]
    );
    let merged_reaches = combined.river_reaches.clone();
    combined.rivers.remove(0);
    combined.river_reaches.clear();
    let (expected, _) = combined.pages().unwrap();
    assert_eq!(pages, expected);
    assert_eq!(combined.river_reaches, merged_reaches);
}
