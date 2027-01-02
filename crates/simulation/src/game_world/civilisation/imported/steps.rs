//! The unit upgrades of a civilisation in one list by the unit they start from. Orders ask for
//! them many times a tick, and the table they come from holds every technology.
use super::TriggeredUpgrade;
use crate::{UnitKind, civilisation::CivilisationRules};
use std::sync::OnceLock;

/// Built at the first question and dropped by every change of the table. It follows from the
/// other fields, so it is neither compared, copied nor stored.
#[derive(Debug, Default)]
pub(in crate::game_world::civilisation) struct Steps(OnceLock<Table>);

#[derive(Debug)]
struct Table {
    /// By the unit they start from; those from one unit keep the order of
    /// [`CivilisationRules::replacements`].
    from: Box<[TriggeredUpgrade]>,
    /// For each unit, the technologies that alone turn another unit into it.
    alone: Box<[u128]>,
}

impl Clone for Steps {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Steps {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Steps {}

impl CivilisationRules {
    fn steps(&self) -> &Table {
        self.steps.0.get_or_init(|| {
            let mut from: Vec<_> = self.replacements().collect();
            let mut alone = vec![0; UnitKind::COUNT];
            for step in from.iter().filter(|s| s.requirement.required == 1) {
                alone[step.upgrade.to as usize] |= step.requirement.technologies;
            }
            from.sort_by_key(|step| step.upgrade.from as usize);
            Table {
                from: from.into(),
                alone: alone.into(),
            }
        })
    }

    /// The technologies that alone turn another unit into this one.
    pub(in crate::game_world::civilisation) fn upgrades_to(&self, kind: UnitKind) -> u128 {
        self.steps().alone[kind as usize]
    }

    /// The identity that an order for this kind will actually queue. A technology may leave a
    /// unit at an intermediate rank, so the kind it becomes is asked again. The bound ends
    /// even a cyclic table.
    pub fn upgrade_unit(&self, mut kind: UnitKind, researched: u128) -> UnitKind {
        let steps = &self.steps().from;
        for _ in 0..UnitKind::COUNT {
            let first = steps.partition_point(|s| (s.upgrade.from as usize) < kind as usize);
            let Some(next) = steps[first..]
                .iter()
                .take_while(|step| step.upgrade.from == kind)
                .find(|step| step.requirement.met(researched))
            else {
                break;
            };
            kind = next.upgrade.to;
        }
        kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::civilisation::{ResearchPrerequisites, UnitUpgrade};

    fn step(from: UnitKind, to: UnitKind, technologies: u128) -> TriggeredUpgrade {
        TriggeredUpgrade {
            requirement: ResearchPrerequisites {
                technologies,
                required: 1,
            },
            upgrade: UnitUpgrade { from, to },
        }
    }

    #[test]
    fn the_sorted_steps_answer_as_the_whole_table_does() {
        let rules = CivilisationRules::public();
        for kind in UnitKind::ALL {
            for researched in (0..crate::Tech::ALL.len())
                .map(|code| 1_u128 << code)
                .chain([0, u128::MAX])
            {
                let mut whole = kind;
                while let Some(next) = rules
                    .replacements()
                    .find(|s| s.upgrade.from == whole && s.requirement.met(researched))
                {
                    whole = next.upgrade.to;
                }
                assert_eq!(rules.upgrade_unit(kind, researched), whole, "{kind:?}");
            }
        }
    }

    #[test]
    fn a_changed_table_is_read_again() {
        let mut rules = CivilisationRules::empty(900);
        let (a, b) = (UnitKind::Militia, UnitKind::Monk);
        assert_eq!(rules.upgrade_unit(a, 1), a);
        rules.add_triggered_upgrade(step(a, b, 1));
        assert_eq!(rules.upgrade_unit(a, 1), b);
        rules.set_unit_available(b, false);
        assert_eq!(rules.upgrade_unit(a, 1), a);
    }
}
