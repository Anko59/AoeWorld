//! Signed Genie damage classes. A zero amount still records class membership.
use super::NativeBlast;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct NativeDamage {
    pub base_armour: i16,
    pub attacks: Vec<(i16, i16)>,
    pub armours: Vec<(i16, i16)>,
    pub blast: NativeBlast,
    pub accuracy: Option<u8>,
}

impl NativeDamage {
    pub(crate) fn valid(&self) -> bool {
        self.attacks.len() <= 256
            && self.armours.len() <= 256
            && self.accuracy.is_none_or(|accuracy| accuracy <= 100)
    }

    pub fn damage_against(&self, target: &Self) -> u16 {
        class_damage(&self.attacks, |id| i32::from(target.armour(id)))
    }

    pub(crate) fn armour(&self, id: i16) -> i16 {
        self.listed_armour(id).unwrap_or(self.base_armour)
    }

    pub(crate) fn listed_armour(&self, id: i16) -> Option<i16> {
        self.armours
            .iter()
            .find_map(|&(class, amount)| (id == class).then_some(amount))
    }
}

pub(crate) fn class_damage(attacks: &[(i16, i16)], mut armour: impl FnMut(i16) -> i32) -> u16 {
    let sum: i32 = attacks
        .iter()
        .map(|&(id, amount)| (i32::from(amount) - armour(id)).max(0))
        .sum();
    sum.min(i32::from(u16::MAX)) as u16
}
