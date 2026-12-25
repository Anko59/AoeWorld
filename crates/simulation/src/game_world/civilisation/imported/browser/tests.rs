use super::*;

#[test]
fn browser_roster_accepts_only_complete_sorted_seat_bindings() {
    let content = NativeBrowserContent {
        owner: 1,
        seats: vec![(PlayerId(0), 1)],
        civilisations: vec![(
            1,
            NativeBrowserSeat {
                units: vec![],
                buildings: vec![],
                research: vec![],
                automatic: vec![],
                prices: NativePrices::default(),
                price_technologies: 0,
            },
        )],
        buttons: vec![(Tech::Loom, 6)],
    };
    let bytes = content.encode();
    let decoded = NativeBrowserContent::decode(&bytes).unwrap();
    assert_eq!(decoded.research_button(Tech::Loom as u8), 6);
    assert_eq!(decoded.research_button(Tech::TownWatch as u8), 0);
    assert!(decoded.owner().is_some());
    assert!(decoded.player(PlayerId(0)).is_some());
    assert!(NativeBrowserContent::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(NativeBrowserContent::decode(&[bytes, vec![0]].concat()).is_err());
    let invalid = NativeBrowserContent {
        seats: vec![(PlayerId(2), 1), (PlayerId(0), 1)],
        ..content
    };
    assert!(NativeBrowserContent::decode(&invalid.encode()).is_err());
}
