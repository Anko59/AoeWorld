//! No bonus and no technology effect disappears in the import unnamed.
use super::*;
use crate::civilisations::{KNOWN, Source, unlisted};

/// The same question to the real game data. Skipped without it, as in CI. Its
/// message holds numbers only, so that it can be passed on.
#[test]
fn every_effect_the_real_catalogue_loses_has_a_reason() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/civilisations.json");
    if !path.is_file() {
        eprintln!("local civilisation catalogue not present: skipped");
        return;
    }
    let pack: CivilisationPack = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let rows = pack.dropped_effects(&[]).unwrap();
    let missing: Vec<_> = unlisted(&rows)
        .into_iter()
        .map(|(kind, count)| format!("{kind} ({count} times)"))
        .collect();
    let unused: Vec<_> = KNOWN
        .iter()
        // The pack does not hold the waiting bonuses: only the import sees them.
        .filter(|entry| entry.sources != [Source::Waiting])
        .filter(|entry| {
            !rows
                .iter()
                .any(|row| row.kind.is_some_and(|kind| entry.covers(kind)))
        })
        .map(|entry| format!("{:?}", entry.what))
        .collect();
    assert!(
        missing.is_empty() && unused.is_empty(),
        "This message holds numbers only and may be passed on. Of what `make \
         assets-de-civilisations` prints, pass on only the last lines, which begin with \
         `Not on the reasoned list`: the others name private game data.\n\
         without a reason:\n{}\nlisted, but nothing loses it:\n{}",
        missing.join("\n"),
        unused.join("\n")
    );
}
