//! Upgrade lines. A civilisation from the import brings every upgrade itself;
//! the built-in ranks stand in only without the data.
use super::CivilisationRules;
use crate::UnitKind;

impl CivilisationRules {
    /// A loaded roster supplies its own ranks even if no upgrades are available.
    pub(crate) fn builtin_lines(&self) -> bool {
        // A named seat may bind a Captain even without a loaded tree.
        self.roster
            .units
            .keys()
            .all(|kind| *kind == UnitKind::Captain || kind.is_imported())
    }

    /// Every rank of `kind`'s line this civilisation can field, earliest first.
    pub fn upgrade_line(&self, kind: UnitKind) -> Vec<UnitKind> {
        let roots = self.production_lines();
        let mut depth = [0_usize; UnitKind::COUNT];
        let mut steps: Vec<_> = self
            .replacements()
            .map(|step| (step.upgrade.from, step.upgrade.to))
            .collect();
        if self.builtin_lines() {
            steps.extend(
                UnitKind::CODES
                    .into_iter()
                    .filter_map(|from| Some((from, from.next_rank()?))),
            );
        }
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
