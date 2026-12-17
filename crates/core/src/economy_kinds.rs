//! Shared discriminants for native and wire representations. Imported unit
//! kinds use a two-byte code: the built-ins, then the imported land slots and
//! naval slots. The catalogue binds these slots in DAT ID order within each ruleset. A saved
//! seat carries the bindings required to replay the game.

mod buildings;
mod units;

// The command slot is a fixed-width integer. Use the discriminant directly in binary
// formats and retain the named kind for human-readable formats.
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
                    <$repr as serde::Serialize>::serialize(&(*self as $repr), serializer)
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
                    let code = <$repr as serde::Deserialize>::deserialize(decoder)?;
                    Self::from_code(code)
                        .ok_or_else(|| serde::de::Error::custom("unknown economy kind"))
                }
            }
        }
    };
}

include!(concat!(env!("OUT_DIR"), "/roster.rs"));
