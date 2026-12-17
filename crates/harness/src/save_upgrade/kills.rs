//! Saved victim keys are integers, outside the UnitKind serializer.
use serde::ser::{SerializeMap, Serializer};
use std::collections::BTreeMap;

pub(super) fn serialize<S: Serializer>(
    kills: &BTreeMap<u16, u32>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(Some(kills.len()))?;
    for (&code, count) in kills {
        if code >= 410 {
            return Err(serde::ser::Error::custom("invalid victim kind"));
        }
        map.serialize_entry(&(code + u16::from(code >= 66)), count)?;
    }
    map.end()
}
