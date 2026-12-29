//! Reads an older snapshot into the current types: fields it lacks take their
//! empty value, and imported unit codes move up past the kinds added since.
//! Each type supplies its field names to the reader as it decodes Postcard.
use serde::de::{
    self, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use std::{cell::Cell, fmt};

use aoe_simulation::{Tech, TradeRecord, UnitKind, WorldSnapshot};

/// `(first version that has it, type, field, its empty value as bytes)`. A
/// variant with fields goes by the name of its enum.
type Field = (u16, &'static str, &'static str, &'static [u8]);

pub(super) const NEW_FIELDS: [Field; 20] = [
    (84, "WorldSnapshot", "camps", &[0]),
    // No order given yet, and none open.
    (86, "WorldSnapshot", "army_orders", &[0, 0]),
    // The game counts a finished building without a tick as new.
    (87, "BuildingRecord", "upkeep_from", &[0]),
    // Nothing owed for old buildings yet, and no wood short.
    (87, "PlayerEconomy", "wood_remainder", &[0]),
    (87, "PlayerEconomy", "wood_short_seconds", &[0]),
    // A villager walking unwatched starts its trip again.
    (88, "UnitRecord", "trip", &[0]),
    // Nothing known of the work behind the current one, nor of meat on the ground.
    (89, "UnitRecord", "build_queue", &[0]),
    (89, "WorldSnapshot", "carcasses", &[0]),
    (89, "WorldSnapshot", "trades", &[0]), // Filled by `start_trades`.
    (89, "WorldSnapshot", "vassal_released", &[0]),
    // No released workers or scouts, patrols, loans or hires.
    (91, "WorldSnapshot", "labour", &[0, 0, 0, 0, 0, 0]),
    // No ship under way with an order to load or to land.
    (92, "WorldSnapshot", "transport_trips", &[0]),
    // No Ranger watches a realm yet, and no King was found.
    (98, "SavedLabour", "patrols", &[0]),
    (98, "WorldSnapshot", "intelligence", &[0, 0, 0, 0]),
    // Earlier saves kept no record of first contact.
    (99, "WorldSnapshot", "meetings", &[0]),
    (100, "Management", "crossing", &[0]),
    (100, "Management", "crossing_after", &[0]),
    (100, "Management", "bridge", &[0]),
    (101, "BridgeSpan", "wooden", &[0]),
    // Every earlier herd was of one species.
    (104, "HerdRecord", "others", &[0]),
];
/// Unit codes written as plain numbers instead of as a unit kind.
const UNIT_CODES: [(&str, &str); 1] = [("ArmyLine", "kind")];
/// Tables with one row per built-in unit kind, and their row for a new kind.
const UNIT_TABLES: [(&str, &str, &[u8]); 1] = [("CivilisationRules", "units", &[0])];

/// Before 89 a save did not name the trade runs, nor who was stopped: every
/// trader starts again, from a Market or Dock the game finds for it.
pub(super) fn start_trades(world: &mut WorldSnapshot, version: u16) {
    if version >= 89 {
        return;
    }
    let traders = world.units.iter().map(|u| &u.unit);
    world.trades = traders
        .filter(|u| u.hp > 0 && u.kind.is_trader())
        .map(|u| TradeRecord {
            unit: u.id,
            from: u.id,
            visited: false,
            to: None,
        })
        .collect();
}

/// Spies became a repeatable service in 98. Forget the one-time research
/// and refund pending orders, which cannot name any target Kings.
pub(super) fn stop_spies(world: &mut WorldSnapshot, version: u16) {
    if version >= 98 {
        return;
    }
    for player in &mut world.players {
        player.researched &= !Tech::Spies.bit();
    }
    for building in &mut world.buildings {
        let owner = building.player;
        building.production_queue.retain(|entry| {
            if entry.kind.technology() != Some(Tech::Spies) {
                return true;
            }
            if let Some(player) = world.players.iter_mut().find(|p| p.player == owner) {
                let stock = &mut player.stockpile;
                stock.food = stock.food.saturating_add(entry.paid.food);
                stock.wood = stock.wood.saturating_add(entry.paid.wood);
                stock.gold = stock.gold.saturating_add(entry.paid.gold);
                stock.stone = stock.stone.saturating_add(entry.paid.stone);
            }
            false
        });
    }
}

/// What has to change in a save of one version, and the bytes that adds.
pub(super) struct Changes {
    version: u16,
    added: Cell<usize>,
}

impl Changes {
    pub(super) fn since(version: u16) -> Self {
        Self {
            version,
            added: Cell::new(0),
        }
    }

    pub(super) fn added(&self) -> usize {
        self.added.get()
    }

    fn missing(&self, owner: &str, field: &str) -> Option<&'static [u8]> {
        NEW_FIELDS
            .iter()
            .find(|(since, o, f, _)| self.version < *since && *o == owner && *f == field)
            .map(|(.., empty)| self.count(empty))
    }

    fn count(&self, bytes: &'static [u8]) -> &'static [u8] {
        self.added.set(self.added.get() + bytes.len());
        bytes
    }

    /// Rows a table of the older save lacks at its end.
    fn rows(&self, owner: &str, field: &str) -> Option<(usize, &'static [u8])> {
        let row = UNIT_TABLES
            .iter()
            .find(|(o, f, _)| *o == owner && *f == field)?
            .2;
        let rows = UnitKind::ALL.len() - usize::from(self.source_units());
        Some((rows, row))
    }

    /// The built-in roster ends at the Master of Coin, Engineer or King.
    /// The first imported unit in the output always follows the live roster.
    fn source_units(&self) -> u16 {
        UnitKind::Engineer as u16 + u16::from(self.version >= 90) + u16::from(self.version >= 97)
    }

    fn unit_code(&self, old: u16) -> u16 {
        let first = self.source_units();
        let code = if old < first {
            old
        } else {
            old - first + UnitKind::ALL.len() as u16
        };
        let width = |code: u16| match code {
            0..0x80 => 1,
            0x80..0x4000 => 2,
            _ => 3,
        };
        self.added.set(self.added.get() + width(code) - width(old));
        code
    }
}

/// A reader, visitor, seed or access that passes everything on, with the
/// changes to make and the name of the enum around it.
pub(super) struct Older<'c, T> {
    inner: T,
    changes: &'c Changes,
    owner: &'static str,
    rows: Option<(usize, &'static [u8])>,
}

impl<'c, T> Older<'c, T> {
    pub(super) fn new(inner: T, changes: &'c Changes) -> Self {
        Self {
            inner,
            changes,
            owner: "",
            rows: None,
        }
    }

    fn wrap<U>(&self, inner: U) -> Older<'c, U> {
        Older::new(inner, self.changes)
    }

    fn of<U>(&self, inner: U, owner: &'static str) -> Older<'c, U> {
        Older {
            owner,
            ..self.wrap(inner)
        }
    }

    fn fields<V>(
        &self,
        visitor: V,
        owner: &'static str,
        fields: &'static [&'static str],
    ) -> Fields<'c, V> {
        Fields {
            inner: visitor,
            changes: self.changes,
            owner,
            fields,
        }
    }
}

macro_rules! read {
    ($($name:ident($($arg:ident: $type:ty),*);)*) => { $(
        fn $name<V: Visitor<'de>>(self, $($arg: $type,)* visitor: V) -> Result<V::Value, D::Error> {
            let visitor = Older { rows: self.rows, ..self.wrap(visitor) };
            self.inner.$name($($arg,)* visitor)
        }
    )* };
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Older<'_, D> {
    type Error = D::Error;

    read! {
        deserialize_any(); deserialize_bool(); deserialize_i8(); deserialize_i16();
        deserialize_i32(); deserialize_i64(); deserialize_i128(); deserialize_u8();
        deserialize_u16(); deserialize_u32(); deserialize_u64(); deserialize_u128();
        deserialize_f32(); deserialize_f64(); deserialize_char(); deserialize_str();
        deserialize_string(); deserialize_bytes(); deserialize_byte_buf();
        deserialize_option(); deserialize_unit(); deserialize_seq(); deserialize_map();
        deserialize_identifier(); deserialize_ignored_any();
        deserialize_unit_struct(name: &'static str);
        deserialize_tuple(len: usize);
        deserialize_tuple_struct(name: &'static str, len: usize);
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        let visitor = self.of(visitor, name);
        self.inner.deserialize_newtype_struct(name, visitor)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        let visitor = self.fields(visitor, name, fields);
        self.inner.deserialize_struct(name, fields, visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        let visitor = self.of(visitor, name);
        self.inner.deserialize_enum(name, variants, visitor)
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

macro_rules! visit {
    ($($name:ident: $type:ty;)*) => { $(
        fn $name<E: de::Error>(self, value: $type) -> Result<V::Value, E> {
            self.inner.$name(value)
        }
    )* };
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Older<'_, V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(f)
    }

    visit! {
        visit_bool: bool; visit_i8: i8; visit_i16: i16; visit_i32: i32; visit_i64: i64;
        visit_i128: i128; visit_u8: u8; visit_u16: u16; visit_u32: u32; visit_u64: u64;
        visit_u128: u128; visit_f32: f32; visit_f64: f64; visit_char: char; visit_str: &str;
        visit_borrowed_str: &'de str; visit_string: String; visit_bytes: &[u8];
        visit_borrowed_bytes: &'de [u8]; visit_byte_buf: Vec<u8>;
    }

    fn visit_none<E: de::Error>(self) -> Result<V::Value, E> {
        self.inner.visit_none()
    }

    fn visit_unit<E: de::Error>(self) -> Result<V::Value, E> {
        self.inner.visit_unit()
    }

    fn visit_some<D: Deserializer<'de>>(self, reader: D) -> Result<V::Value, D::Error> {
        let reader = self.wrap(reader);
        self.inner.visit_some(reader)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, reader: D) -> Result<V::Value, D::Error> {
        if self.owner == "UnitKind" {
            let code = self
                .changes
                .unit_code(de::Deserialize::deserialize(reader)?);
            return self
                .inner
                .visit_newtype_struct(de::value::U16Deserializer::new(code));
        }
        let reader = self.wrap(reader);
        self.inner.visit_newtype_struct(reader)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, items: A) -> Result<V::Value, A::Error> {
        let items = Older {
            rows: self.rows,
            ..self.wrap(items)
        };
        self.inner.visit_seq(items)
    }

    fn visit_map<A: MapAccess<'de>>(self, items: A) -> Result<V::Value, A::Error> {
        let items = self.wrap(items);
        self.inner.visit_map(items)
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<V::Value, A::Error> {
        let data = self.of(data, self.owner);
        self.inner.visit_enum(data)
    }
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Older<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<S::Value, D::Error> {
        let reader = Older {
            rows: self.rows,
            ..self.wrap(reader)
        };
        self.inner.deserialize(reader)
    }
}

/// Reads the value a newer version added.
fn empty<'de, S: DeserializeSeed<'de>, E: de::Error>(
    seed: S,
    bytes: &'static [u8],
) -> Result<S::Value, E> {
    seed.deserialize(&mut postcard::Deserializer::from_bytes(bytes))
        .map_err(E::custom)
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Older<'_, A> {
    type Error = A::Error;

    fn next_element_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, A::Error> {
        // The size of the older table is known, so its end is seen before the
        // seed is spent on it.
        if self.inner.size_hint() == Some(0)
            && let Some((rows @ 1.., row)) = self.rows
        {
            self.rows = Some((rows - 1, row));
            return empty(seed, self.changes.count(row)).map(Some);
        }
        let seed = self.wrap(seed);
        self.inner.next_element_seed(seed)
    }

    fn size_hint(&self) -> Option<usize> {
        let more = self.rows.map_or(0, |(rows, _)| rows);
        self.inner.size_hint().map(|size| size + more)
    }
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Older<'_, A> {
    type Error = A::Error;

    fn next_key_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, A::Error> {
        let seed = self.wrap(seed);
        self.inner.next_key_seed(seed)
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, A::Error> {
        let seed = self.wrap(seed);
        self.inner.next_value_seed(seed)
    }

    fn size_hint(&self) -> Option<usize> {
        self.inner.size_hint()
    }
}

impl<'de, 'c, A: EnumAccess<'de>> EnumAccess<'de> for Older<'c, A> {
    type Error = A::Error;
    type Variant = Older<'c, A::Variant>;

    fn variant_seed<S: DeserializeSeed<'de>>(
        self,
        seed: S,
    ) -> Result<(S::Value, Self::Variant), A::Error> {
        let (changes, owner) = (self.changes, self.owner);
        let (value, variant) = self.inner.variant_seed(seed)?;
        let variant = Older {
            owner,
            ..Older::new(variant, changes)
        };
        Ok((value, variant))
    }
}

impl<'de, A: VariantAccess<'de>> VariantAccess<'de> for Older<'_, A> {
    type Error = A::Error;

    fn unit_variant(self) -> Result<(), A::Error> {
        self.inner.unit_variant()
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value, A::Error> {
        let seed = self.wrap(seed);
        self.inner.newtype_variant_seed(seed)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, A::Error> {
        let visitor = self.wrap(visitor);
        self.inner.tuple_variant(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, A::Error> {
        let visitor = self.fields(visitor, self.owner, fields);
        self.inner.struct_variant(fields, visitor)
    }
}

/// Reads the fields of one struct in order, with the empty value for each one
/// the older save lacks.
struct Fields<'c, T> {
    inner: T,
    changes: &'c Changes,
    owner: &'static str,
    fields: &'static [&'static str],
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Fields<'_, V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(f)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, items: A) -> Result<V::Value, A::Error> {
        self.inner.visit_seq(Fields {
            inner: items,
            changes: self.changes,
            owner: self.owner,
            fields: self.fields,
        })
    }
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Fields<'_, A> {
    type Error = A::Error;

    fn next_element_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, A::Error> {
        let Some((field, rest)) = self.fields.split_first() else {
            return Ok(None);
        };
        self.fields = rest;
        if let Some(bytes) = self.changes.missing(self.owner, field) {
            return empty(seed, bytes).map(Some);
        }
        if UNIT_CODES.contains(&(self.owner, *field)) {
            let Some(old) = self.inner.next_element()? else {
                return Ok(None);
            };
            let code = de::value::U16Deserializer::new(self.changes.unit_code(old));
            return seed.deserialize(code).map(Some);
        }
        self.inner.next_element_seed(Older {
            rows: self.changes.rows(self.owner, field),
            ..Older::new(seed, self.changes)
        })
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.fields.len())
    }
}
