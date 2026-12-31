//! Check the field list against the actual saved types.
use super::{Value, WorldSnapshot, place, small_world};
use aoe_core::{ConquestEvent, ConquestKind, EntityId, PlayerId, Seed, TileCoord};
use aoe_simulation::{GameWorld, UnitRecord};
use serde::de::{self, Visitor};

/// Answers a struct with its name and fields, as an error; an enum with its name
/// and the fields of its Captain or FoundTown case.
struct Shape;
impl<'de> serde::Deserializer<'de> for Shape {
    type Error = serde::de::value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("not a struct"))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom(format!("{name} {fields:?}")))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_some(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        cases: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        let variant = if name == "GovernorGoal" {
            "FoundTown"
        } else {
            "Captain"
        };
        let index = cases.iter().position(|case| *case == variant).unwrap();
        visitor.visit_enum(Case(name, index as u32))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct newtype_struct seq tuple tuple_struct map identifier ignored_any
    }
}

struct Case(&'static str, u32);
impl<'de> de::EnumAccess<'de> for Case {
    type Error = serde::de::value::Error;
    type Variant = Self;

    fn variant_seed<S: de::DeserializeSeed<'de>>(
        self,
        seed: S,
    ) -> Result<(S::Value, Self), Self::Error> {
        let case = seed.deserialize(de::value::U32Deserializer::new(self.1))?;
        Ok((case, self))
    }
}
impl<'de> de::VariantAccess<'de> for Case {
    type Error = serde::de::value::Error;

    fn unit_variant(self) -> Result<(), Self::Error> {
        Err(de::Error::custom("no fields"))
    }

    fn newtype_variant_seed<S: de::DeserializeSeed<'de>>(
        self,
        _: S,
    ) -> Result<S::Value, Self::Error> {
        Err(de::Error::custom("no fields"))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("no fields"))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        serde::Deserializer::deserialize_struct(Shape, self.0, fields, visitor)
    }
}

fn shape<T: de::DeserializeOwned>() -> String {
    <T as serde::Deserialize>::deserialize(Shape)
        .err()
        .unwrap()
        .to_string()
}

/// The shape of the records in a list of the world.
fn record<T: de::DeserializeOwned>(_: fn(&WorldSnapshot) -> &Vec<T>) -> String {
    shape::<T>()
}

/// The shape of what a unit was set to.
fn setting<T: de::DeserializeOwned>(_: fn(&UnitRecord) -> &Option<T>) -> String {
    shape::<Option<T>>()
}

#[test]
fn every_listed_field_exists_in_the_saved_types() {
    let saved = [
        shape::<WorldSnapshot>(),
        shape::<aoe_core::BridgeSpan>(),
        shape::<aoe_simulation::GovernorGoal>(),
        record(|world| &world.players),
        record(|world| &world.buildings),
        record(|world| &world.units),
        setting(|unit| &unit.management),
    ];
    for (_, owner, field, _) in super::super::older::NEW_FIELDS {
        if owner == "SavedLabour" {
            // The labour type is private, but the named export includes it.
            let mut world = Value::serialized(&small_world(5)).unwrap();
            let labour = super::super::field(&mut world, "labour").unwrap();
            super::super::field(labour, field).unwrap();
            continue;
        }
        if owner == "Engagement" {
            // The clock type is private too.
            let mut world = Value::serialized(&super::walking::held_fight().1).unwrap();
            let clock = super::walking::clocks(&mut world).pop().unwrap();
            super::super::field(clock, field).unwrap();
            continue;
        }
        if owner == "ArmyOrder" {
            // Private too.
            let mut world = Value::serialized(&super::army::open_order().1).unwrap();
            super::super::field(super::army::order(&mut world), field).unwrap();
            continue;
        }
        if owner == "Conquests" {
            // Private too.
            let mut world = Value::serialized(&small_world(5)).unwrap();
            let conquests = super::super::field(&mut world, "conquests").unwrap();
            super::super::field(conquests, field).unwrap();
            continue;
        }
        if owner == "HerdRecord" {
            // Private too; a village starts with herds.
            let (game, _) = GameWorld::default_with_village(Seed(5));
            let mut world = Value::serialized(&game.snapshot([0; 32]).unwrap()).unwrap();
            let herds = super::super::field(&mut world, "herd_recovery").unwrap();
            super::super::field(&mut herds.as_array_mut().unwrap()[0], field).unwrap();
            continue;
        }
        let (owner, field) = (format!("{owner} ["), format!("{field:?}"));
        assert!(
            saved
                .iter()
                .any(|shape| shape.starts_with(&owner) && shape.contains(&field)),
            "{owner}{field}] is not saved"
        );
    }
}

/// `world` with one species listed in herd `at`, or None past the last herd.
pub(super) fn with_other(world: &WorldSnapshot, at: usize) -> Option<WorldSnapshot> {
    let mut named = Value::serialized(world).unwrap();
    let herds = super::super::field(&mut named, "herd_recovery").unwrap();
    let herd = herds.as_array_mut().unwrap().get_mut(at)?;
    let kind = super::super::field(herd, "kind").unwrap().clone();
    *super::super::field(herd, "others").unwrap() = Value::Array(vec![kind]);
    Some(named.deserialized().unwrap())
}

#[test]
fn an_earlier_herd_reads_as_one_of_a_single_species() {
    #[derive(serde::Serialize)]
    struct Old(u32, u8, u16, Vec<u32>, Option<u64>);
    #[derive(serde::Deserialize)]
    struct HerdRecord {
        id: u32,
        kind: u8,
        capacity: u16,
        members: Vec<u32>,
        due: Option<u64>,
        others: Vec<u8>,
    }
    let bytes = postcard::to_allocvec(&Old(7, 1, 3, vec![7, 8], Some(9))).unwrap();
    let changes = super::super::older::Changes::since(101);
    let mut reader = postcard::Deserializer::from_bytes(&bytes);
    let herd = <HerdRecord as serde::Deserialize>::deserialize(super::super::older::Older::new(
        &mut reader,
        &changes,
    ))
    .unwrap();
    assert_eq!((herd.id, herd.kind, herd.capacity), (7, 1, 3));
    assert_eq!((herd.members, herd.due), (vec![7, 8], Some(9)));
    assert!(herd.others.is_empty());
    assert_eq!(changes.added(), 1);
}

/// Where the length of an empty map of sieges is saved: right before the conquests so far.
/// No save older than snapshot 108 has it.
pub(super) fn sieges(world: &WorldSnapshot) -> usize {
    let fall = ConquestEvent {
        tick: 1,
        kind: ConquestKind::SeatCaptured,
        winner: PlayerId(1),
        loser: PlayerId(0),
        entity: EntityId(1),
        attacker: None,
        at: TileCoord::new(1, 1),
    };
    let history = place(world, |other| {
        let mut named = Value::serialized(&*other).unwrap();
        let conquests = super::super::field(&mut named, "conquests").unwrap();
        *super::super::field(conquests, "history").unwrap() =
            Value::serialized(&vec![fall]).unwrap();
        *other = named.deserialized().unwrap();
    });
    history - 1
}

/// Before 114 the world ended just before the empty guard list. The
/// envelope ends with one more byte for the absent history.
pub(super) fn without_guards(world: &WorldSnapshot) -> Vec<u8> {
    assert!(world.version < 114);
    let mut bytes = super::encode(world);
    assert_eq!(bytes.remove(bytes.len() - 2), 0);
    bytes
}
