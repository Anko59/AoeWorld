//! Upgrade lines from the compiled seat catalogue.
use super::CivilisationRules;
use crate::UnitKind;

impl CivilisationRules {
    /// Include each contributor to a counted promotion in the SDK.
    pub fn upgraded_sources(&self, tech: crate::Tech) -> impl Iterator<Item = UnitKind> + '_ {
        self.replacements()
            .filter(move |step| step.requirement.technologies & tech.bit() != 0)
            .map(|step| step.upgrade.from)
    }

    /// Every rank of `kind`'s line this civilisation can field, earliest first.
    pub fn upgrade_line(&self, kind: UnitKind) -> Vec<UnitKind> {
        let roots = self.production_lines();
        let mut depth = [0_usize; UnitKind::COUNT];
        let steps: Vec<_> = self
            .replacements()
            .map(|step| (step.upgrade.from, step.upgrade.to))
            .collect();
        // A rank is as deep as the longest chain of upgrades that reaches it.
        for _ in 0..steps.len() {
            let mut moved = false;
            for &(from, to) in &steps {
                if depth[to as usize] <= depth[from as usize] {
                    depth[to as usize] = depth[from as usize] + 1;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        let mut line: Vec<_> = UnitKind::CODES
            .into_iter()
            .filter(|&member| roots[member as usize] == roots[kind as usize])
            .filter(|&member| self.unit_available(member))
            .collect();
        line.sort_by_key(|&member| (depth[member as usize], member as u16));
        line
    }
}
