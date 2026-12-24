//! Unit-code shims of the one-shot save conversion. The harness tests this file
//! and also writes it into `aoe-core` of the temporary exporter checkout, where
//! `codes.patch` makes the unit-kind serializer and the per-kind tables call it.
//! Six council seats were inserted after the last built-in unit, so every old
//! unit code from `FIRST_MOVED` up (all imported land and naval units) moves
//! by `INSERTED`.
use serde::{
    Serialize, Serializer,
    ser::{Error, SerializeMap},
};
use std::collections::BTreeMap;

/// The first old unit code that moved: the first imported land unit.
pub const FIRST_MOVED: u16 = 67;
/// How many unit kinds were inserted before it.
pub const INSERTED: u16 = 6;
/// How many unit codes the old numbering had (built in, imported land, naval).
pub const OLD_COUNT: u16 = 411;

/// The new code of the unit that had `code` in the old numbering.
pub fn unit_code(code: u16) -> u16 {
    code + INSERTED * u16::from(code >= FIRST_MOVED)
}

/// A per-kind tally keyed by raw victim code (`UnitTally::kills`).
pub fn kills<S: Serializer>(kills: &BTreeMap<u16, u32>, serializer: S) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(Some(kills.len()))?;
    for (&code, count) in kills {
        if code >= OLD_COUNT {
            return Err(S::Error::custom("invalid victim kind"));
        }
        map.serialize_entry(&unit_code(code), count)?;
    }
    map.end()
}

/// A table with one row per built-in unit (`CivilisationRules::units`): the
/// new built-in kinds get empty rows after the old ones, the rows keep their
/// kind's index.
pub fn slots<T: Serialize, S: Serializer>(
    rows: &[Option<T>],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if rows.len() != usize::from(FIRST_MOVED) {
        return Err(S::Error::custom("expected the old built-in unit rows"));
    }
    let empty = None;
    serializer.collect_seq(
        rows.iter()
            .chain(std::iter::repeat_n(&empty, usize::from(INSERTED))),
    )
}
