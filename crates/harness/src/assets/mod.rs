//! `aoe-harness assets`: inspect, import and verify the local asset packs.
mod dat_table;
mod de_civ;
#[path = "tests/makefile.rs"]
#[cfg(test)]
mod makefile_tests;
mod overlay;
#[path = "tests/overlay.rs"]
#[cfg(test)]
mod overlay_tests;

mod series_art;

use clap::Subcommand;
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub(crate) enum AssetCommand {
    /// Generate the current browser rules, art metadata and GPU programs.
    BrowserShaders,
    /// Regenerate all unit animation metadata from the installed DE DAT.
    UnitTable {
        install: PathBuf,
    },
    Inspect {
        input: Option<PathBuf>,
    },
    Import {
        input: Option<PathBuf>,
    },
    Verify {
        pack: Option<PathBuf>,
    },
    /// Decode empires2.dat into a local-only name to sprite table.
    DatTable {
        input: Option<PathBuf>,
        /// Numeric Feudal survey of a licensed DE VER 8.9 dat file.
        #[arg(long)]
        de: Option<PathBuf>,
    },
    /// Generate a private DE civilisation roster and Franks rule comparison.
    DeCivRoster {
        install: PathBuf,
    },
    /// Generate the private base civilisation rules and emblems used by skirmish.
    DeCivilisations {
        install: PathBuf,
    },
    /// Attach the private civilisation animation category to a local asset pack.
    DeCivilisationsArt {
        install: PathBuf,
        base: PathBuf,
    },
    /// Imports DAT units and buildings from a Definitive Edition install.
    ImportDe {
        install: PathBuf,
        base: Option<PathBuf>,
    },
    /// Local complete-DE versus trial native-scale composition evidence.
    DeReference {
        install: PathBuf,
        output: PathBuf,
    },
    /// JPEG web copies and a manifest of the generated paintings (local only).
    SeriesArt {
        source: PathBuf,
        #[arg(default_value = "local-assets/series-art")]
        output: PathBuf,
    },
    /// Local native-scale proof of a pack building recipe (no public pixels).
    BuildingPreview {
        pack: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 109)]
        unit: i32,
        #[arg(long)]
        recipe: Option<PathBuf>,
    },
}

pub(crate) fn browser_shaders() -> impl Iterator<Item = (&'static str, &'static str)> {
    ["ordinary", "mixing"]
        .into_iter()
        .zip(aoe_rendering::shader_data::browser_shaders())
}

pub(crate) fn run(command: AssetCommand) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        AssetCommand::DeCivRoster { install } => de_civ::run(&install, false)?,
        AssetCommand::DeCivilisations { install } => de_civ::run(&install, true)?,
        AssetCommand::DeCivilisationsArt { install, base } => de_civ::art(&install, &base)?,
        AssetCommand::UnitTable { install } => aoe_assets::de::unit_catalog::generate(&install)?,
        AssetCommand::BrowserShaders => {
            let actors: Vec<_> = aoe_assets::catalog::units::SPRITES
                .iter()
                .map(|s| {
                    [
                        s.id,
                        u32::from(s.stride),
                        u32::from(s.millis),
                        u32::from(s.phases),
                    ]
                })
                .collect();
            let content = serde_json::json!({
                "rules": aoe_simulation::browser_content(),
                "actors": actors,
                "researchTooltips": aoe_simulation::browser_research_tooltips()
            });
            std::fs::create_dir_all("web/pkg")?;
            std::fs::write("web/pkg/content.json", serde_json::to_vec(&content)?)?;
            for (name, source) in browser_shaders() {
                std::fs::write(format!("web/pkg/{name}.wgsl"), source)?;
            }
        }
        AssetCommand::SeriesArt { source, output } => series_art::run(&source, &output)?,
        AssetCommand::DeReference { install, output } => {
            aoe_assets::de::reference(&install, &output)?;
        }
        AssetCommand::Inspect { input } => {
            let input = input.unwrap_or_else(|| PathBuf::from("local-assets/trial"));
            println!(
                "{}",
                serde_json::to_string_pretty(&aoe_assets::pack::inspect(&input)?)?
            );
        }
        AssetCommand::BuildingPreview {
            pack,
            output,
            unit,
            recipe,
        } => {
            if !output.starts_with(".cache")
                || output
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
            {
                return Err("building proof must stay below ignored .cache/".into());
            }
            let manifest = aoe_assets::pack::verify(&pack)?;
            let custom;
            let recipe = if let Some(path) = recipe {
                custom = serde_json::from_slice::<aoe_assets::dat::BuildingComposition>(
                    &std::fs::read(path)?,
                )?;
                &custom
            } else {
                manifest
                    .buildings
                    .iter()
                    .find(|b| b.unit_id == unit)
                    .ok_or("building recipe missing from pack")?
            };
            aoe_assets::pack::composite::render(&pack, &manifest, recipe, &output)?;
            println!("wrote native-scale local composite {}", output.display());
        }
        AssetCommand::Import { input } => {
            let input = input.unwrap_or_else(|| {
                let trial = PathBuf::from("local-assets/trial");
                let game_data = trial.join("Data");
                if game_data.is_dir() { game_data } else { trial }
            });
            println!(
                "{}",
                aoe_assets::pack::import(&input, Path::new("local-assets/packs"))?.display()
            );
        }
        AssetCommand::DatTable { input, de } => {
            if let Some(path) = de {
                return dat_table::de(&path, Path::new("local-assets/dat-table"));
            }
            let input = input.unwrap_or_else(|| PathBuf::from("local-assets/trial/Data"));
            dat_table::run(&input, Path::new("local-assets/dat-table"))?;
        }
        AssetCommand::ImportDe { install, base } => {
            let packs = Path::new("local-assets/packs");
            let report = aoe_assets::de::import(&install, packs)?;
            let base = match base {
                Some(base) => Some(base),
                None => overlay::default_base(packs, &report.pack)?,
            };
            if let Some(base) = base {
                overlay::attach(&base, &report.pack)?;
            } else {
                println!("no unique base pack to attach; set AOE_ASSET_PACK=<base> when importing");
            }
            println!("{}", report.pack.display());
            for entry in &report.entries {
                let first = &entry.frames[0];
                println!(
                    "{:<24} {:<18} {:>3} frames  frame0 {}x{}  body {}x{}",
                    entry.building,
                    entry.role,
                    entry.frames.len(),
                    first.width,
                    first.height,
                    first.body.0,
                    first.body.1
                );
            }
            for (building, role, file) in &report.absent {
                println!("absent: {building} {role} ({file})");
            }
        }
        AssetCommand::Verify { pack } => {
            let packs = if let Some(pack) = pack {
                vec![pack]
            } else {
                std::fs::read_dir("local-assets/packs")?
                    .filter_map(|item| item.ok().map(|value| value.path()))
                    .filter(|path| path.is_dir())
                    .collect()
            };
            if packs.is_empty() {
                return Err("no local asset packs found".into());
            }
            for pack in packs {
                let manifest = aoe_assets::pack::verify(&pack)?;
                println!(
                    "verified {}: {} frames across {} pages",
                    pack.display(),
                    manifest.frames.len(),
                    manifest.pages.len()
                );
            }
        }
    }
    Ok(())
}
