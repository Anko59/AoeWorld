use super::{Civilisation, CivilisationRules, Slots};

/// Object classes reached by the DAT's land unit refund task. The game pack's
/// class fields omit the 900 offset the XS class selector uses.
const REFUND_CLASSES: [i16; 12] = [0, 4, 6, 12, 18, 19, 23, 35, 36, 43, 44, 47];
const RAZE_CLASSES: [i16; 3] = [3, 49, 52];
/// The paired Blackwood records register half of the unit cost per member in
/// the same installed task table.
const PAIRED_REFUND_ACTORS: [u16; 2] = [2579, 2581];

pub(super) fn compile(civ: &Civilisation, slots: &Slots, rules: &mut CivilisationRules) {
    let refund = factor(civ, 295, 10_000.0);
    if refund > 0 {
        for (&id, row) in &civ.objects {
            if REFUND_CLASSES.contains(&row.unit_class)
                && let Some(kind) = slots.unit(id)
            {
                let permyriad = if PAIRED_REFUND_ACTORS.contains(&id) {
                    refund / 2
                } else {
                    refund
                };
                if permyriad > 0 {
                    rules.set_death_refund(kind, permyriad);
                }
            }
        }
    }
    let raze = factor(civ, 291, 10.0);
    if raze > 0 {
        for (&id, classes) in &slots.object_classes {
            if RAZE_CLASSES.iter().any(|class| classes.contains(class))
                && let Some(kind) = slots.building(id)
            {
                rules.set_raze_reward(kind, raze);
            }
        }
    }
}

fn factor(civ: &Civilisation, resource: i16, scale: f64) -> u16 {
    let value = civ.passive.iter().filter(|row| row.1 == resource).fold(
        0.0,
        |base, &(op, _, mode, _, n)| {
            let value = f64::from(n);
            match (op, mode) {
                (1, 0) => value,
                (1, 1) => base + value,
                (6, _) => base * value,
                _ => base,
            }
        },
    );
    (value * scale).round().clamp(0.0, 10_000.0) as u16
}
