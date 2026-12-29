//! Only the licensed installation supplies regional animation metadata.
//! The portable catalogue uses distinct test sheets with invented timings.
use std::{env, error::Error, fs, path::PathBuf};

type Clip = (usize, i16, u32, u16, u8, u16, f32, f32, bool);

fn main() -> Result<(), Box<dyn Error>> {
    let path = "../../local-assets/wildlife-poses.json";
    println!("cargo:rerun-if-changed={path}");
    let rows: Vec<Clip> = match fs::File::open(path) {
        Ok(file) => {
            if file.metadata()?.len() > 256 * 1024 {
                return Err("oversized animal descriptors".into());
            }
            let entries: Vec<Clip> = serde_json::from_reader(file)?;
            if entries.is_empty() {
                return Err("empty animal descriptors".into());
            }
            entries
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let mut source = String::new();
    if rows.is_empty() {
        if PathBuf::from("../../local-assets").is_dir() {
            println!("cargo:warning=no local animal descriptors, regional animals use test sheets");
        }
        source.push_str(include_str!("src/catalog/units/portable.rs"));
    } else {
        source.push_str("pub(super) const SOURCES:[ActorSource;Pose::NeutralCapybaraDecay as usize+1-NAMED_SLOTS]=[");
        for (i, (pose, unit, id, cells, frames, angles, seconds, replay, terminal)) in
            rows.into_iter().enumerate()
        {
            let graphic = id.checked_sub(200_000).ok_or("invalid animal graphic")?;
            if frames == 0
                || angles != 16
                || u16::from(frames) * angles > cells
                || seconds <= 0.0
                || replay < 0.0
            {
                return Err("invalid animal clip".into());
            }
            source.push_str(&format!(r#"{{
                assert!(NAMED_SLOTS+{i}=={pose});
                assert!(crate::de::unit_catalog::BINDINGS[crate::de::unit_catalog::BINDINGS.len()-(Pose::NeutralCapybaraDecay as usize+1-{pose})].unit=={unit});
                ActorSource::animal({id},native::Graphic{{stem:"dat_{graphic}",cells:{cells},stride:{frames},angles:{angles},seconds:{seconds:?},replay_delay:{replay:?}}},{terminal})
            }},"#));
        }
        source.push_str("];");
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").ok_or("missing output directory")?)
            .join("regional.rs"),
        source,
    )?;
    Ok(())
}
