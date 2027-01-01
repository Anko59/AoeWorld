//! The seat's Captain, compiled once. All four types keep the Castle card and its price.
//! The DAT class decides what counters him, not whether he may lead companies.
use crate::civilisation::{Catalogue, CivilisationRules, UnitBinding};
use crate::{DamageKind, UnitKind};
use aoe_core::CaptainType::*;

impl CivilisationRules {
    pub(in crate::game_world::civilisation) fn set_captain_type(&mut self, name: &str) {
        for kind in [UnitKind::Captain, UnitKind::General] {
            self.set_leader_type(name, kind);
        }
    }

    fn set_leader_type(&mut self, name: &str, kind: UnitKind) {
        let (Some((speciality, _)), Some(stock)) =
            (aoe_core::captain(name), Catalogue(Some(self)).unit(kind))
        else {
            return;
        };
        let Some(hero) = aoe_core::manager_art_unit(name, stock.name) else {
            return;
        };
        let mut combat = *stock.combat;
        // The stock mounted Captain is the reference, and the mirrored fights of
        // `captain/tests/types.rs` set the others beside him. Ranged leaders have the
        // first shots and wear less armour. Foot leaders are slow and hard to kill.
        match speciality {
            Infantry => {
                combat.hp = 390;
                combat.attack = 23;
                combat.melee_armour = 6;
                combat.pierce_armour = 5;
                combat.attack_period_centiseconds = 200;
                combat.speed_hundredths = Some(106);
            }
            Cavalry => {}
            Archer => {
                combat.hp = 355;
                combat.attack_kind = DamageKind::Pierce;
                combat.range = 5;
                combat.melee_armour = 5;
                combat.pierce_armour = 4;
                combat.attack_period_centiseconds = 160;
                combat.speed_hundredths = Some(105);
            }
            CavalryArcher => {
                combat.hp = 385;
                combat.attack_kind = DamageKind::Pierce;
                combat.range = 4;
                combat.melee_armour = 3;
                combat.pierce_armour = 4;
                combat.attack_period_centiseconds = 160;
            }
        }
        self.bind_unit(
            kind,
            UnitBinding {
                // The plain role: screens show the civilisation's own title for it.
                name: stock.name.to_owned(),
                native_id: hero,
                class: speciality.dat_class(),
                age: stock.age,
                counted: None,
                required: stock.required,
                sites: stock.sites.to_vec(),
                buttons: Vec::new(),
            },
        );
        self.set_unit(combat);
    }
}
