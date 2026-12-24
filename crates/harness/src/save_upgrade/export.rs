//! Built only in a temporary copy of the current checkout. `codes.patch` makes
//! it write every unit code, per-kind table row and victim tally at its new
//! place (six council seats were inserted before the imported units). For a
//! snapshot 78 save `layout.patch` also makes the fields added since skip
//! deserialization, so the old layout reads into the current types with their
//! fresh-restore values.
use super::SaveFile;
use crate::GameplayService;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// The shift is exactly +6 over this roster: refuse to build against another one.
const _: () = assert!(
    aoe_simulation::UnitKind::ALL.len() == 73 && aoe_simulation::UnitKind::COUNT == 417
);

impl GameplayService {
    pub fn export_legacy_save() -> Result<()> {
        let mut args = std::env::args_os().skip(1);
        let source = args.next().ok_or("missing source")?;
        let output = args.next().ok_or("missing output")?;
        let pack = args.next();
        let bytes = std::fs::read(source)?;
        let (mut save, rest) = postcard::take_from_bytes::<SaveFile>(&bytes)?;
        if !rest.is_empty() || save.version != 62 {
            return Err("expected save 62".into());
        }
        match save.world.version {
            78 => {
                let pack = pack.ok_or("a snapshot 78 save needs the civilisation pack")?;
                let classes = unit_classes(&std::fs::read(pack)?)?;
                let mut filled = 0_usize;
                for unit in save.world.upgrade_imported_units() {
                    unit.unit_class = *classes.get(&unit.native_id).ok_or_else(|| {
                        format!("no unit class for native unit {}", unit.native_id)
                    })?;
                    filled += 1;
                }
                eprintln!("filled unit_class on {filled} imported units");
            }
            81 => {}
            _ => return Err("expected snapshot 78 or 81".into()),
        }
        std::fs::write(output, postcard::to_allocvec(&save)?)?;
        Ok(())
    }
}

/// The DAT unit class of every native object, which is the same in every civilisation.
fn unit_classes(pack: &[u8]) -> Result<BTreeMap<u16, i16>> {
    let pack: serde_json::Value = serde_json::from_slice(pack)?;
    let mut classes = BTreeMap::new();
    let civilisations = pack["civilisations"]
        .as_array()
        .ok_or("the pack has no civilisations")?;
    for civilisation in civilisations {
        let objects = civilisation["objects"]
            .as_object()
            .ok_or("a civilisation has no objects")?;
        for (id, object) in objects {
            let class = object["unit_class"]
                .as_i64()
                .ok_or("an object has no unit_class")?;
            let (id, class) = (id.parse::<u16>()?, i16::try_from(class)?);
            if *classes.entry(id).or_insert(class) != class {
                return Err(format!("native object {id} has two unit classes").into());
            }
        }
    }
    Ok(classes)
}
