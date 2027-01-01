use super::*;

/// Native asset generation only; keep every balance number in its owning table.
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub fn browser_content() -> impl serde::Serialize + std::ops::Deref<Target = [i32]> {
    let mut data = encode_rules(None);
    let mut seat = crate::civilisation::NativeBrowserContent::standard().encode();
    data.push(seat.len() as i32);
    seat.resize(seat.len().next_multiple_of(4), 0);
    data.extend(
        seat.as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(i32::from_le_bytes),
    );
    Startup(data)
}

/// The SDK reads the same records directly. Only the startup JSON needs
/// compression, since it also carries the sprites and research tooltips.
struct Startup(Vec<i32>);

impl std::ops::Deref for Startup {
    type Target = [i32];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl serde::Serialize for Startup {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let raw: Vec<_> = self[4..]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9);
        (
            PACKED,
            self[1],
            self[2],
            self[3],
            packed.len(),
            STANDARD.encode(packed),
        )
            .serialize(serializer)
    }
}

/// Project the active seat's queue rules using the same format as generic content.
pub fn browser_content_for(profile: Option<&crate::civilisation::CivilisationRules>) -> Vec<i32> {
    let mut data = encode_rules(profile);
    data.push(0);
    data
}

fn encode_rules(profile: Option<&crate::civilisation::CivilisationRules>) -> Vec<i32> {
    use crate::{TechEffect, TechRequirement};
    let catalogue = crate::civilisation::Catalogue(profile);
    let mut data = vec![
        MAGIC,
        crate::BUILDING_RULES.len() as i32,
        catalogue.technologies().count() as i32,
        crate::UNIT_COMBAT.len() as i32,
    ];
    let price = |c: Stockpile| [c.food as i32, c.wood as i32, c.gold as i32, c.stone as i32];
    for r in crate::BUILDING_RULES {
        data.push(r.kind as i32);
        let Some(site) = catalogue.building(r.kind) else {
            continue;
        };
        data.extend(price(site.cost));
        let trainable = r
            .trainable
            .iter()
            .filter(|&&kind| profile.is_none_or(|profile| profile.unit_available(kind)))
            .fold(0_u128, |m, k| m | (1 << *k as u8));
        data.extend([
            site.footprint[0],
            site.footprint[1],
            site.age as i32,
            i32::from(site.buildable),
            site.requires.map_or(0, |k| k as i32 + 1),
            trainable as i32,
            (trainable >> 32) as i32,
            (trainable >> 64) as i32,
            i32::from(r.blocks),
            i32::from(site.hp),
            i32::from(site.population_support),
        ]);
    }
    for r in catalogue.technologies() {
        let tech = r.tech;
        let (capacity, carry, fish_carry, commission) = match r.effect {
            TechEffect::VillagerEconomy {
                capacity_permyriad,
                carry,
                fish_carry,
                commission,
                ..
            } => (capacity_permyriad, carry, fish_carry, commission),
            _ => (0, 0, 0, None),
        };
        data.extend([tech as i32, r.building as i32, r.age as i32]);
        data.extend(price(r.cost));
        let (required, kinds, count) = match r.requires {
            TechRequirement::Technology(t) => (t as i32 + 1, 0, 0),
            TechRequirement::BuildingKinds { kinds, count } => (
                0,
                kinds.iter().fold(0, |m, k| m | (1 << *k as u8)),
                count as i32,
            ),
            _ => (0, 0, 0),
        };
        let requirement = r.baseline(profile).requirement;
        let mask = requirement.map_or(0, |req| req.technologies);
        let excludes = profile.map_or(0, |rules| rules.purchase_exclusions(tech));
        data.extend([
            required,
            kinds,
            count,
            r.seconds as i32,
            capacity as i32,
            i32::from(profile.is_none_or(|profile| profile.tech_available(tech)))
                | (i32::from(r.spies_service) << 1)
                | (i32::from(profile.is_some_and(|p| p.prerequisite_only(tech))) << 2),
            requirement.map_or(0, |req| i32::from(req.required)),
            mask as i32,
            (mask >> 32) as i32,
            (mask >> 64) as i32,
            (mask >> 96) as i32,
            excludes as i32,
            (excludes >> 32) as i32,
            (excludes >> 64) as i32,
            (excludes >> 96) as i32,
            i32::from(carry),
            i32::from(fish_carry),
            commission.map_or(0, |rate| i32::from(rate) + 1),
        ]);
    }
    for r in crate::UNIT_COMBAT {
        let r = profile
            .and_then(|profile| profile.unit(r.kind))
            .copied()
            .unwrap_or(r);
        let training = r.training.unwrap_or(UnitTraining {
            cost: UnitCost::default(),
            seconds: 0,
        });
        let c = training.cost;
        data.extend([
            r.kind as i32,
            i32::from(r.hp),
            i32::from(r.attack),
            r.attack_kind as i32,
            i32::from(r.melee_armour),
            i32::from(r.pierce_armour),
            r.attack_period_centiseconds as i32,
            r.speed_hundredths.map_or(-1, |speed| speed as i32),
            i32::from(r.range),
            i32::from(r.min_range),
            i32::from(r.los),
            c.food as i32,
            c.wood as i32,
            c.gold as i32,
            c.stone as i32,
            training.seconds as i32,
            r.kind.required_age() as i32,
            catalogue
                .unit(r.kind)
                .and_then(|row| row.required)
                .map_or(0, |t| t as i32 + 1),
        ]);
    }
    let seat = match profile {
        Some(rules) => rules,
        None => crate::civilisation::CivilisationRules::public(),
    };
    data.push(i32::from(seat.fishing_base_capacity()));
    data
}
