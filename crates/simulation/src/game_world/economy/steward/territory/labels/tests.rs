use super::*;

#[test]
fn territory_preserves_every_component_including_the_last_partial_group() {
    let labels: Vec<_> = (0..AREA)
        .map(|at| match at / WIDTH % 4 {
            0 => 0,
            1 => 1,
            2 => u32::from(at % 3 != 0),
            _ => at as u32 + 1,
        })
        .collect();
    let packed = Labels::pack(&labels);
    assert_eq!(packed.mixed.len(), AREA.div_ceil(WIDTH) / 4);
    for (at, &label) in labels.iter().enumerate() {
        assert_eq!(packed.get(at), label);
    }

    let distinct: Vec<_> = (1..=AREA as u32).collect();
    let packed = Labels::pack(&distinct);
    for (at, &label) in distinct.iter().enumerate() {
        assert_eq!(packed.get(at), label);
    }
}
