//! Register local Rust strategies here. Only the headless runner resolves
//! names. No network request or live match can select a code candidate.
//!
//! On a candidate branch implement aoe_ai::Candidate, add a static reference
//! to REGISTERED (or let `make ai-evolve` list it in ai_evolve::candidates) and put its unique name in a seat's "code" field. Omission
//! selects "default". JSONL seats record Hz and BLAKE3 of the resolved config.
//! Alternatives also record their name and prefix the hash input with the
//! binary digest and zero-terminated name, so rebuilding can change identity.
//! The corpus canaries (`aoe_ai::corpus`, `canary-` names) resolve here too.
use super::BoxError;
use aoe_ai::{Candidate, Config, Reference};
use serde::Deserialize;

const REGISTERED: &[&dyn Candidate] = &[
    &Reference,
    #[cfg(test)]
    &super::tests::Hold,
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(default = "reference")]
    code: String,
    #[serde(flatten)]
    config: Config,
}

fn reference() -> String {
    Reference.name().to_owned()
}

pub(super) fn resolve(name: &str) -> Result<&'static dyn Candidate, BoxError> {
    REGISTERED
        .iter()
        .copied()
        .find(|candidate| candidate.name() == name)
        .or_else(|| aoe_ai::corpus::canary(name))
        .or_else(|| {
            crate::ai_evolve::candidates::ALL
                .iter()
                .find(|(file, _)| *file == name)
                .map(|(_, candidate)| *candidate)
        })
        .ok_or_else(|| format!("unknown code candidate {name:?}").into())
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Config>, BoxError> {
    serde_json::from_slice::<Vec<Entry>>(bytes)?
        .into_iter()
        .map(|mut entry| {
            entry.config.strategy = resolve(&entry.code)?;
            Ok(entry.config)
        })
        .collect()
}

/// The corpus entries named by `which` ("all" or one name), each as seat 0 of a game of
/// `seats` seats whose other seats run today's AI.
pub(super) fn corpus_seats(which: &str, seats: usize) -> Result<Vec<Vec<Config>>, BoxError> {
    let entries: Vec<Config> = aoe_ai::corpus::configs()?
        .into_iter()
        .filter(|config| which == "all" || config.name == which)
        .collect();
    if entries.is_empty() {
        return Err(format!("no corpus entry {which:?}").into());
    }
    Ok(entries
        .into_iter()
        .map(|entry| {
            let mut game = vec![Config::default(); seats];
            game[0] = entry;
            game
        })
        .collect())
}

/// Stream the actual local build once, including uncommitted candidate edits.
pub(super) fn build_id() -> Result<blake3::Hash, BoxError> {
    static ID: std::sync::LazyLock<std::io::Result<blake3::Hash>> =
        std::sync::LazyLock::new(|| {
            let mut file = std::fs::File::open(std::env::current_exe()?)?;
            let mut hash = blake3::Hasher::new();
            std::io::copy(&mut file, &mut hash)?;
            Ok(hash.finalize())
        });
    Ok(*ID.as_ref().map_err(ToString::to_string)?)
}
