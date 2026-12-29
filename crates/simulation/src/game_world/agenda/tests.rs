use super::*;

#[test]
fn replacing_deadlines_matches_an_ordered_table_across_ring_wraps_and_late_drains() {
    let mut agenda = Agenda::default();
    let phase = Phase::Mover;
    let mut table = BTreeMap::new();
    let mut tick = 0u64;
    let mut state = 0x3e27_5416_ae90_52c1u64;
    assert_eq!(agenda.storage_bytes(), 0);
    for step in 0u64..400 {
        for _ in 0..23 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let id = EntityId(((state >> 24) % 79) as u32);
            if state.is_multiple_of(4) {
                agenda.cancel(phase, id);
                table.remove(&id);
            } else {
                let due = tick + ((state >> 37) % (3 * WHEEL));
                table.insert(id, due);
                agenda.schedule(phase, id, due);
                agenda.schedule(phase, id, due);
            }
        }
        let through = tick
            + if step.is_multiple_of(19) {
                WHEEL + 21
            } else {
                step % 7
            };
        let mut actual = Vec::new();
        let mut expected = Vec::new();
        table.retain(|&id, due| {
            if *due <= through {
                expected.push(id);
            }
            *due > through
        });
        assert_eq!(
            agenda.drain(phase, through, &mut actual),
            !expected.is_empty()
        );
        assert_eq!(actual, expected);
        assert_eq!(agenda.pending(phase), table.len());
        tick = through + 1;
    }
    assert!(agenda.storage_bytes() > 0);
}
