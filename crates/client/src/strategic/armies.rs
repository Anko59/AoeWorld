use aoe_protocol::UnitKind;

/// Only occupied kinds consume space, even with a large seat catalogue.
#[derive(Default)]
pub(crate) struct ArmyKinds {
    counts: Vec<(UnitKind, u16)>,
    total: u16,
}

impl ArmyKinds {
    pub(crate) fn add(&mut self, kind: UnitKind) {
        match self.counts.binary_search_by_key(&kind, |row| row.0) {
            Ok(index) => self.counts[index].1 += 1,
            Err(index) => self.counts.insert(index, (kind, 1)),
        }
        self.total += 1;
    }

    pub(crate) fn complete_dominant(&self, size: u16) -> Option<UnitKind> {
        if size == 0 || self.total != size {
            return None;
        }
        self.counts
            .iter()
            .rev()
            .max_by_key(|row| row.1)
            .map(|row| row.0)
    }
}
