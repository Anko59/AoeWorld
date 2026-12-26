//! The in-memory census is indexed by full command code. Only nonempty
//! entries cross the wire, in canonical order with no allocation on decode.
use super::UnitKind;
use serde::{
    Deserializer, Serializer,
    de::{Error, SeqAccess, Visitor},
    ser::SerializeSeq,
};
use std::fmt;
const KINDS: usize = UnitKind::COUNT;

pub(super) fn serialize<S: Serializer>(
    counts: &[u32; KINDS],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let rows = counts.iter().enumerate().filter(|(_, n)| **n != 0);
    let mut list = serializer.serialize_seq(Some(rows.clone().count()))?;
    for (code, count) in rows {
        list.serialize_element(&(code as u16, count))?;
    }
    list.end()
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<[u32; KINDS], D::Error> {
    struct Census;
    impl<'de> Visitor<'de> for Census {
        type Value = [u32; KINDS];
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("sorted nonempty unit counts")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|size| size > KINDS) {
                return Err(A::Error::custom("oversized census"));
            }
            let mut counts = [0; KINDS];
            let mut next = 0;
            while let Some((code, count)) = seq.next_element::<(u16, u32)>()? {
                let index = usize::from(code);
                if index < next || index >= KINDS || count == 0 {
                    return Err(A::Error::custom("invalid unit count"));
                }
                counts[index] = count;
                next = index + 1;
            }
            Ok(counts)
        }
    }
    deserializer.deserialize_seq(Census)
}
