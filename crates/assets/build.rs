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
    // A table made before the last pose or species change must not stop the
    // build that regenerates it: each row is used only where it still fits.
    let mut source = include_str!("src/catalog/units/portable.rs").to_string();
    if rows.is_empty() && PathBuf::from("../../local-assets").is_dir() {
        println!("cargo:warning=no local animal descriptors, regional animals use test sheets");
    }
    source.push_str(if rows.is_empty() {
        "pub(super) const SOURCES:[ActorSource;COUNT]=PORTABLE;"
    } else {
        "pub(super) const SOURCES:[ActorSource;COUNT]={let mut clips=PORTABLE;"
    });
    let close = if rows.is_empty() { "" } else { "clips};" };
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
        source.push_str(&format!(r#"
            if {i}<COUNT && NAMED_SLOTS+{i}=={pose} && crate::de::unit_catalog::BINDINGS[crate::de::unit_catalog::BINDINGS.len()-(Pose::NeutralCapybaraDecay as usize+1-{pose})].unit=={unit} {{
                clips[{i}]=ActorSource::animal({id},native::Graphic{{stem:"dat_{graphic}",cells:{cells},stride:{frames},angles:{angles},seconds:{seconds:?},replay_delay:{replay:?}}},{terminal});
            }}"#));
    }
    source.push_str(close);
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").ok_or("missing output directory")?)
            .join("regional.rs"),
        source,
    )?;
    Ok(())
}
