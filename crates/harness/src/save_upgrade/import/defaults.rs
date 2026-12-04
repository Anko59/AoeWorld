use super::{UpgradeResult, field, insert};
use aoe_core::{PlayerId, Seed, WorldConfig};
use aoe_simulation::{
    GameWorld, RelicVictory,
    civilisation::{NativeDamage, NativePrices},
};
use ciborium::value::Value;

/// World fields added after snapshot 53 (save 47).
pub(super) const EMPTY_WORLD_FIELDS: &[&str] = &["flares", "chat", "navy"];
/// World fields added after snapshot 58 (save 52).
pub(super) const SINCE_58: &[&str] = &["navy", "chat"];

pub(super) fn world(snapshot: &mut Value, fields: &[&str]) -> UpgradeResult<()> {
    let world = GameWorld::new(WorldConfig::new(64, 64, Seed(0))?)?;
    let empty = world
        .snapshot([0; 32])
        .ok_or("could not take a new-game snapshot for upgrade defaults")?;
    copy_defaults(snapshot, &Value::serialized(&empty)?, fields)
}

/// Relic fields added by snapshot 62 (#1360). Nobody had opted into allied relic
/// victory, and a held or won victory belonged to its leader alone.
pub(super) fn relics(relics: &mut Value) -> UpgradeResult<()> {
    let victory: Option<RelicVictory> = field(relics, "victory")?.deserialized()?;
    let victors = match victory {
        Some(RelicVictory::Holding { player, .. } | RelicVictory::Won(player)) => vec![player],
        None => Vec::new(),
    };
    insert(relics, "allied_victory", &Vec::<PlayerId>::new())?;
    insert(relics, "victors", &victors)
}

pub(super) fn civilisation(rules: &mut Value, damage: &Value) -> UpgradeResult<()> {
    insert(rules, "prices", &NativePrices::default())?;
    for catalogue in ["unit_damage", "building_damage"] {
        let rows = field(rules, catalogue)?
            .as_map_mut()
            .ok_or("expected a catalogue of native damage")?;
        for (_, row) in rows {
            copy_defaults(row, damage, &["blast", "accuracy"])?;
        }
    }
    Ok(())
}

pub(super) fn damage() -> UpgradeResult<Value> {
    Ok(Value::serialized(&NativeDamage::default())?)
}

// Upstream additions can land in different orders. Use the compiled types to
// know which of these explicitly supported fields exist in the target format.
pub(super) fn copy_defaults(row: &mut Value, new: &Value, supported: &[&str]) -> UpgradeResult<()> {
    let fields = new.as_map().ok_or("expected a named record of defaults")?;
    for (key, value) in fields {
        if let Some(name) = key.as_text()
            && supported.contains(&name)
        {
            insert(row, name, value)?;
        }
    }
    Ok(())
}
