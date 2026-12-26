use super::*;

#[test]
fn every_cost_including_unreachable_matches_the_field_cutoff() {
    let raw: Vec<_> = (0..=u16::MAX)
        .chain([0, 255, 256, REACH, u16::MAX])
        .collect();
    let packed = Costs::pack(&raw);
    for (slot, &cost) in raw.iter().enumerate() {
        let stored = packed.get(slot);
        assert_eq!(
            (stored <= REACH).then_some(stored),
            (cost <= REACH).then_some(cost)
        );
    }
    assert_eq!(packed.bytes(), raw.len() + raw.len().div_ceil(64) * 8);
}
