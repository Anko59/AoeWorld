//! The catalogue of the nightly game. A ranked night plays every realm's own civilisation and
//! fails without it; a trial, a local exercise or `AOE_CIVILISATIONS=0` goes on without and
//! says so.
use super::{Options, Result};
use aoe_server::civilisations::Civilisations;
use std::{fs, path::PathBuf};

const INSTALLED: &str = "local-assets/civilisations.json";

pub(super) fn load(options: &Options) -> Result<Option<Civilisations>> {
    if std::env::var("AOE_CIVILISATIONS").as_deref() == Ok("0") {
        eprintln!(
            "benchmark-stages: AOE_CIVILISATIONS=0, every realm plays the general civilisation"
        );
        return Ok(None);
    }
    let path = options
        .civilisations
        .clone()
        .unwrap_or_else(|| PathBuf::from(INSTALLED));
    let ranked = options.league.is_some() && !options.league_trial;
    if !path.is_file() {
        if ranked || options.civilisations.is_some() {
            return Err(format!(
                "benchmark-stages: no civilisation catalogue at {}: this game is not played \
                 without civilisations",
                path.display()
            )
            .into());
        }
        eprintln!(
            "benchmark-stages: TRIAL OR EXERCISE without a catalogue: every realm plays the \
             general civilisation"
        );
        return Ok(None);
    }
    let loaded = Civilisations::load(&path);
    // The programs of the field are built and run beside this file.
    if options.remove_civilisations {
        fs::remove_file(&path)?;
    }
    Ok(Some(loaded?))
}
