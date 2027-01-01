//! Building counts belong to the exact roster used for this decision.
use super::{Building, BuildingKind};
use std::ops::{Deref, DerefMut};

pub(super) type Counts = [[usize; 2]; BuildingKind::CODES.len()];

pub struct BuildingRoster {
    rows: Vec<Building>,
    counts: Option<Counts>,
}

impl BuildingRoster {
    pub(super) fn new(rows: Vec<Building>, counts: Counts) -> Self {
        Self {
            rows,
            counts: Some(counts),
        }
    }

    pub(super) fn count(&self, kind: BuildingKind, complete: bool) -> usize {
        if let Some(counts) = &self.counts {
            return counts[kind as usize][usize::from(complete)];
        }
        self.rows
            .iter()
            .filter(|b| b.kind == kind && (b.complete || !complete))
            .count()
    }
}

impl Deref for BuildingRoster {
    type Target = Vec<Building>;

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl DerefMut for BuildingRoster {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // Managers normally only read this snapshot. Any edit, including
        // changing completion in place, makes the initial census obsolete.
        self.counts = None;
        &mut self.rows
    }
}

impl<'a> IntoIterator for &'a BuildingRoster {
    type Item = &'a Building;
    type IntoIter = std::slice::Iter<'a, Building>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}
