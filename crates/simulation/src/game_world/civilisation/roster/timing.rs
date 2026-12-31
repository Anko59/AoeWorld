//! When a unit's blow lands and how long it takes to fall, for every kind the
//! import names. Without the data the built-in tables stand in.
use super::CivilisationRules;
use crate::UnitKind;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitTiming {
    pub windup_millis: Option<u16>,
    pub death_millis: Option<u16>,
}

impl CivilisationRules {
    pub fn set_unit_timing(&mut self, kind: UnitKind, timing: UnitTiming) {
        self.roster.timing.insert(kind, timing);
    }

    pub fn unit_timing(&self, kind: UnitKind) -> Option<UnitTiming> {
        self.roster.timing.get(&kind).copied()
    }
}
