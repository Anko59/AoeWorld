//! What a state is, in words a reader can check: its game time, its units, how many seats are
//! alive, how many villagers and soldiers stand idle, and which management layers (the Steward,
//! the General, the Vassal) exist and have given orders. The owner's complaint about the old save
//! was that nobody could see it was full of idle units; every state says it in one line.
use aoe_simulation::{GameWorld, OrderIssuer, UnitKind, UnitTask, unit_combat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One management layer: the seats that have one, how many of it stand, and the movement orders
/// it had given since the game began.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Layer {
    pub seats: usize,
    pub units: u64,
    pub orders: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Description {
    pub tick: u64,
    pub game_seconds: u64,
    pub units: u64,
    pub buildings: u64,
    pub seats: usize,
    /// Seats that own a living unit or a standing building.
    pub seats_alive: usize,
    pub villagers: u64,
    /// Villagers with no movement, gathering, building or garrison order.
    pub idle_villagers: u64,
    /// Units that can attack, the management units apart.
    pub soldiers: u64,
    /// Soldiers with no order, not moving and with no target.
    pub idle_soldiers: u64,
    /// Villagers a Steward manages.
    pub managed_villagers: u64,
    pub stewards: Layer,
    pub generals: Layer,
    pub vassals: Layer,
}

fn idle_soldier(world: &GameWorld, unit: &aoe_simulation::GameUnit) -> bool {
    world.movement_order(unit.id).is_none()
        && !unit.moving
        && !unit.planning
        && unit.attack_target.is_none()
        && matches!(unit.task, UnitTask::Idle)
}

fn layer(world: &GameWorld, kind: UnitKind, issuer: OrderIssuer) -> (BTreeSet<u16>, u64, u64) {
    let (mut seats, mut units) = (BTreeSet::new(), 0);
    for unit in world
        .units()
        .filter(|unit| unit.hp > 0 && unit.kind == kind)
    {
        seats.insert(unit.player.0);
        units += 1;
    }
    (seats, units, world.order_demand()[issuer as usize].orders)
}

/// The description of `world`, a match of `seats` seats.
pub(crate) fn of(world: &GameWorld, seats: usize) -> Description {
    let census = world.state_census();
    let mut alive: BTreeSet<u16> = BTreeSet::new();
    let (mut soldiers, mut idle_soldiers) = (0, 0);
    for unit in world.units().filter(|unit| unit.hp > 0) {
        alive.insert(unit.player.0);
        let managing = matches!(unit.kind, UnitKind::Steward | UnitKind::Vassal);
        if unit.kind != UnitKind::Villager && !managing && unit_combat(unit.kind).attack > 0 {
            soldiers += 1;
            idle_soldiers += u64::from(idle_soldier(world, &unit));
        }
    }
    alive.extend(
        world
            .buildings()
            .filter(|building| building.hp > 0)
            .map(|building| building.player.0),
    );
    let layer = |kind, issuer| {
        let (holders, units, orders) = layer(world, kind, issuer);
        Layer {
            seats: holders.len(),
            units,
            orders,
        }
    };
    let hz = u64::from(world.config().tick_hz).max(1);
    Description {
        tick: world.tick().0,
        game_seconds: world.tick().0 / hz,
        units: census.units,
        buildings: world.buildings().count() as u64,
        seats,
        seats_alive: alive.len(),
        villagers: census.villagers,
        idle_villagers: census.idle_villagers,
        soldiers,
        idle_soldiers,
        managed_villagers: census.steward_villagers,
        stewards: layer(UnitKind::Steward, OrderIssuer::Steward),
        generals: layer(UnitKind::General, OrderIssuer::General),
        vassals: layer(UnitKind::Vassal, OrderIssuer::Vassal),
    }
}

/// `12345` as `12,345`.
pub(crate) fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn share(part: u64, whole: u64) -> String {
    if whole == 0 {
        "none".to_owned()
    } else {
        format!("{:.1}%", part as f64 * 100.0 / whole as f64)
    }
}

impl Layer {
    fn words(self, name: &str, orders: bool) -> String {
        if self.seats == 0 {
            return format!("no {name}");
        }
        let given = if orders {
            format!(", {} orders so far", grouped(self.orders))
        } else {
            String::new()
        };
        format!(
            "{name} in {} seat{} ({} unit{}{given})",
            self.seats,
            if self.seats == 1 { "" } else { "s" },
            grouped(self.units),
            if self.units == 1 { "" } else { "s" },
        )
    }
}

impl Description {
    /// One line: `name: game time, units, seats alive, idle shares, management layers`. `live`: the
    /// description was read from the running long game, whose counters of orders and of villagers a
    /// Steward manages are real; a resumed state starts them at zero (they are not saved), so a
    /// description read after a resume leaves them out rather than say 0.
    pub(crate) fn line(&self, name: &str, live: bool) -> String {
        format!(
            "{name}: game time {}:{:02}, {} units and {} buildings, {} of {} seats alive, {} of {} \
             villagers idle, {} of {} soldiers idle; management layers: {}, {}, {}{}",
            self.game_seconds / 60,
            self.game_seconds % 60,
            grouped(self.units),
            grouped(self.buildings),
            self.seats_alive,
            self.seats,
            share(self.idle_villagers, self.villagers),
            grouped(self.villagers),
            share(self.idle_soldiers, self.soldiers),
            grouped(self.soldiers),
            self.stewards.words("Steward", live),
            self.generals.words("General", live),
            self.vassals.words("Vassal", live),
            if live && self.managed_villagers > 0 {
                format!(
                    " (the Stewards manage {} villagers)",
                    grouped(self.managed_villagers)
                )
            } else {
                String::new()
            }
        )
    }
}
