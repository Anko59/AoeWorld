use super::*;

pub(super) fn refusals_between(first: &Sample, last: &Sample) -> BTreeMap<String, u64> {
    last.group_ride_refusals
        .iter()
        .map(|(reason, &total)| {
            let before = first.group_ride_refusals.get(reason).copied().unwrap_or(0);
            (reason.clone(), grew(before, total))
        })
        .collect()
}
