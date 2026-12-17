use super::NativeCoverage;

impl NativeCoverage<'_> {
    pub(crate) fn prioritize(&self, required: &mut [u32]) -> usize {
        // Stable two-way partition: no general comparison sort is needed for
        // the binary cold/covered priority, and each group retains its order.
        let mut warm = Vec::new();
        let mut cold = 0;
        for index in 0..required.len() {
            let id = required[index];
            if self.covered.binary_search(&id).is_ok() {
                warm.push(id);
            } else {
                required[cold] = id;
                cold += 1;
            }
        }
        required[cold..].copy_from_slice(&warm);
        cold
    }

    /// Cold blocking layers still come first. Give a one-shot without
    /// pixels a turn before spending the upload budget refining poses
    /// already on screen. Keep every current cell in the pinned set.
    pub(crate) fn admit_transients(
        &self,
        art: &aoe_rendering::GameArt,
        required: &mut Vec<u32>,
        cold: usize,
        transient: Vec<u32>,
    ) {
        if transient.is_empty() {
            return;
        }
        let mut missing = std::collections::BTreeSet::new();
        for &(id, fallback, blocks) in self.substitutes {
            if !blocks && fallback == 0 {
                missing.insert(id);
            }
        }
        // Interleave subsequent phases with looping poses so a busy
        // scene cannot leave a death frozen on its first resident cell.
        // Hits need pinning, but cost no upload. They must not spend
        // either side's turn (e.g. a long row of settled corpses).
        let mut loops = required.split_off(cold).into_iter();
        required.extend(transient.iter().copied().filter(|id| missing.contains(id)));
        for id in transient.into_iter().filter(|id| !missing.contains(id)) {
            if !super::resident(art, id) {
                for pose in loops.by_ref() {
                    required.push(pose);
                    if !super::resident(art, pose) {
                        break;
                    }
                }
            }
            required.push(id);
        }
        required.extend(loops);
    }
}
