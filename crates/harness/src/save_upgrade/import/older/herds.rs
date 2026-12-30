//! The pending herd births an older save holds where the numbers of the land
//! are now.
use super::Changes;
use serde::de::{self, SeqAccess};

/// Reads past them, ahead of the empty numbers that take their place.
pub(super) fn read_past<'de, A: SeqAccess<'de>>(
    changes: &Changes,
    owner: &str,
    field: &str,
    items: &mut A,
) -> Result<(), A::Error> {
    if changes.version >= 106 || (owner, field) != ("WorldSnapshot", "wildlife_ranges") {
        return Ok(());
    }
    // Id, species, capacity, members, birth tick and, from 105, the others.
    type Herd = (u32, u8, u16, Vec<u32>, Option<u64>);
    let missing = || de::Error::custom("missing herds");
    let bytes = if changes.version < 105 {
        let herds = items.next_element::<Vec<Herd>>()?.ok_or_else(missing)?;
        postcard::experimental::serialized_size(&herds)
    } else {
        let herds = items
            .next_element::<Vec<(Herd, Vec<u8>)>>()?
            .ok_or_else(missing)?;
        postcard::experimental::serialized_size(&herds)
    };
    let bytes = bytes.map_err(de::Error::custom)?;
    changes.removed.set(changes.removed.get() + bytes);
    Ok(())
}
