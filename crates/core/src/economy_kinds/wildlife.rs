//! One species code per Gaia object. Roles control orders and AI, never artwork.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimalRole {
    Herdable,
    Prey,
    Quarry,
    Predator,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WildlifeRules {
    pub name: &'static str,
    pub native_id: u16,
    pub class: u8,
    pub role: AnimalRole,
    pub hp: u16,
    pub food: u16,
    pub attack: u16,
    pub speed_milli: u16,
    pub speed_hundredths: u16,
    pub gather_hundredths: u16,
    pub decay_milli: u16,
    pub sight_tiles: u8,
    /// Fog LOS from unit data, separate from AI acquisition distance.
    pub los_tiles: u8,
    pub chase_tiles: u8,
    pub attack_period_centiseconds: u32,
}

impl WildlifeRules {
    // Opening kits use the four common food and combat profiles. The
    // importer checks these gameplay rules against every licensed object.
    const fn for_species(
        kind: AnimalKind,
        name: &'static str,
        native_id: u16,
        class: u8,
        base_food: u16,
    ) -> Self {
        use AnimalKind::*;
        let (hp, food, attack, speed_milli, los_tiles, attack_period_centiseconds, decay_milli) =
            match kind {
                CowA | CowB | CowC | CowD | WaterBuffalo => (14, 150, 0, 650, 3, 0, 250),
                ChickenA | ChickenB | ChickenC => (5, 75, 0, 750, 3, 0, 125),
                WildChickenA | WildChickenB | WildChickenC | HareA | HareB | ArcticHare
                | Pheasant => (3, 75, 0, 250, 2, 0, 125),
                Peacock => (5, 85, 0, 475, 3, 0, 125),
                Seal => (5, base_food, 0, 600, 2, 0, 250),
                Elk => (75, 380, 5, 850, 4, 200, 400),
                _ if class == 58 => (7, base_food, 0, 700, 3, 0, 250),
                _ if class == 9 => (5, base_food, 0, 737, 2, 0, 250),
                _ if base_food != 0 => {
                    let meat = match kind {
                        Javelina => 300,
                        Elephant | Rhinoceros | AsianElephant => 400,
                        _ => base_food,
                    };
                    (75, meat, 7, 800, 4, 200, 400)
                }
                _ => {
                    let hp = match kind {
                        DireWolf => 50,
                        RabidWolf | Caiman => 20,
                        BrownBear | PolarBear => 30,
                        _ => 25,
                    };
                    let attack = match kind {
                        DireWolf | PolarBear => 4,
                        Caiman => 2,
                        _ => 3,
                    };
                    let bear = matches!(kind, BlackBear | BrownBear | PolarBear);
                    let slow = bear || matches!(kind, Snake | Caiman | Crocodile | KomodoDragon);
                    (
                        hp,
                        0,
                        attack,
                        if slow { 590 } else { 700 },
                        if bear { 10 } else { 12 },
                        200,
                        500,
                    )
                }
            };
        use AnimalRole::*;
        // Map DAT gait to the simulation's movement scale for each behaviour.
        // Retain relative speeds within a class (e.g. hens vs grazing cattle).
        let (role, gather_hundredths, sight_tiles, chase_tiles, pace, base) = match class {
            58 => (Herdable, 33, 2, 0, 70, 700),
            9 => (Prey, 41, 4, 0, 100, 737),
            10 if food != 0 => (Quarry, 41, 0, 8, 96, 800),
            _ => (Predator, 0, 6, 0, 105, 700),
        };
        Self {
            name,
            native_id,
            class,
            role,
            hp,
            food,
            attack,
            speed_milli,
            speed_hundredths: ((speed_milli as u32 * pace + base / 2) / base) as u16,
            gather_hundredths,
            decay_milli,
            sight_tiles,
            los_tiles,
            chase_tiles,
            attack_period_centiseconds,
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/wildlife.rs"));

impl AnimalKind {
    pub const fn rules(self) -> &'static WildlifeRules {
        &WILDLIFE_RULES[self as usize]
    }
    pub const fn role(self) -> AnimalRole {
        self.rules().role
    }
    pub const fn is_herdable(self) -> bool {
        matches!(self.role(), AnimalRole::Herdable)
    }
    pub const fn is_prey(self) -> bool {
        matches!(self.role(), AnimalRole::Prey)
    }
    pub const fn is_quarry(self) -> bool {
        matches!(self.role(), AnimalRole::Quarry)
    }
    pub const fn is_predator(self) -> bool {
        matches!(self.role(), AnimalRole::Predator)
    }
    pub const fn huntable(self) -> bool {
        self.rules().food != 0 && !self.is_herdable()
    }
}
