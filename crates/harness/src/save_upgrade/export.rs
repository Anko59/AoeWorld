//! Built only in a temporary copy of the current checkout. The patch makes the
//! fields added since snapshot 78 skip deserialization, so the old layout reads
//! into the current types with their fresh-restore values.
use super::SaveFile;
use crate::GameplayService;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

impl GameplayService {
    pub fn export_legacy_save() -> Result<()> {
        let mut args = std::env::args_os().skip(1);
        let source = args.next().ok_or("missing source")?;
        let output = args.next().ok_or("missing output")?;
        let pack = args.next().ok_or("missing civilisation pack")?;
        let bytes = std::fs::read(source)?;
        let (mut save, rest) = postcard::take_from_bytes::<SaveFile>(&bytes)?;
        if !rest.is_empty() || (save.version, save.world.version) != (62, 78) {
            return Err("expected save 62 / snapshot 78".into());
        }
        let classes = unit_classes(&std::fs::read(pack)?)?;
        let mut filled = 0_usize;
        for unit in save.world.upgrade_imported_units() {
            unit.unit_class = *classes
                .get(&unit.native_id)
                .ok_or_else(|| format!("no unit class for native unit {}", unit.native_id))?;
            filled += 1;
        }
        eprintln!("filled unit_class on {filled} imported units");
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
