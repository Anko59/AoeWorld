//! Shared discriminants for native and wire representations. Imported unit
//! kinds use a two-byte code: the built-ins, then the imported land slots and
//! naval slots. The catalogue binds these slots in DAT ID order within each ruleset. A saved
//! seat carries the bindings required to replay the game.

mod stores;
pub use stores::*;
mod buildings;
mod class;
pub use class::{CompanyKind, UnitClass};
mod units;
mod wildlife;
pub use wildlife::{AnimalKind, AnimalRole, WILDLIFE_RULES, WildlifeRules};

// The command slot is a fixed-width integer. Use the discriminant directly in binary
// formats and retain the named kind for human-readable formats. The newtype
// adds no byte; it lets a save conversion tell a kind from any other number.
#[doc(hidden)]
#[macro_export]
macro_rules! serialise_economy_kind {
    ($kind:ident: $repr:ident; $($variant:ident),+ $(,)?) => {
        impl serde::Serialize for $kind {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                if serializer.is_human_readable() {
                    let name = match self {
                        $(Self::$variant => stringify!($variant),)+
                    };
                    serializer.serialize_str(name)
                } else {
                    serializer.serialize_newtype_struct(stringify!($kind), &(*self as $repr))
                }
            }
        }
        impl<'de> serde::Deserialize<'de> for $kind {
            fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
                if decoder.is_human_readable() {
                    let name = <String as serde::Deserialize>::deserialize(decoder)?;
                    match name.as_str() {
                        $(stringify!($variant) => Ok(Self::$variant),)+
                        _ => Err(serde::de::Error::custom("unknown economy kind")),
                    }
                } else {
                    struct Code;
                    impl<'de> serde::de::Visitor<'de> for Code {
                        type Value = $repr;
                        fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                            f.write_str(stringify!($kind))
                        }
                        fn visit_newtype_struct<D: serde::Deserializer<'de>>(
                            self,
                            decoder: D,
                        ) -> Result<$repr, D::Error> {
                            serde::Deserialize::deserialize(decoder)
                        }
                    }
                    let code = decoder.deserialize_newtype_struct(stringify!($kind), Code)?;
                    Self::from_code(code)
                        .ok_or_else(|| serde::de::Error::custom("unknown economy kind"))
                }
            }
        }
    };
}

include!(concat!(env!("OUT_DIR"), "/roster.rs"));
