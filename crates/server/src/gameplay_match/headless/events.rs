//! `ai-games --events`: everything that happened in a game, for the league's authors to query
//! (docs/ai-league.md). A second of game time apart it compares the world with what it was; the
//! game itself never notices. One table a row kind, columns by tabs, the first column its name.
mod minute;
mod order;
#[cfg(test)]
mod tests;

use super::{HeadlessError, HeadlessMatch};
use crate::gameplay_match::AppliedOrder;
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_simulation::{
    BuildingKind, GameBuilding, GameUnit, GameWorld, UnitKind, UnitTask, civilisation::KindNames,
};
use flate2::{Compression, write::GzEncoder};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

/// A second, and a minute, of the ten ticks a headless match runs.
const SECOND: u64 = 10;
const MINUTE: u64 = 600;

type Out = BufWriter<GzEncoder<File>>;

#[derive(Clone, Copy)]
enum Kind {
    Unit(UnitKind),
    Building(BuildingKind),
}

impl Kind {
    fn name(self, names: &KindNames) -> &str {
        match self {
            Self::Unit(kind) => names.unit(kind),
            Self::Building(kind) => names.building(kind),
        }
    }
}

/// A building as it was a second ago: a razed one leaves nothing behind to read.
struct Standing {
    owner: PlayerId,
    kind: String,
    at: TileCoord,
    complete: bool,
}

#[derive(Default)]
struct Realm {
    age: String,
    researched: u128,
    alive: bool,
    /// Villager seconds without work since the last minute.
    idle: u64,
}

/// Writes the events of one match.
pub struct EventLog {
    out: Out,
    players: Vec<PlayerId>,
    commands: BTreeMap<(u16, &'static str), u64>,
    /// Kind and owner of every unit and building there ever was, to name an attacker that is gone.
    known: BTreeMap<EntityId, (PlayerId, Kind)>,
    fallen: std::collections::BTreeSet<EntityId>,
    standing: BTreeMap<EntityId, Standing>,
    realms: BTreeMap<PlayerId, Realm>,
    conquests: usize,
    meetings: usize,
    all_met: bool,
    last: Option<u64>,
    /// Taken from the seats' rules when the first state is seen.
    names: KindNames,
}

fn write(out: &mut Out, row: std::fmt::Arguments<'_>) -> std::io::Result<()> {
    out.write_fmt(row)?;
    out.write_all(b"\n")
}

fn tile(unit: &GameUnit) -> TileCoord {
    unit.position.tile_floor()
}

fn is_soldier(kind: UnitKind) -> bool {
    !kind.builds() && crate::gameplay_match::result::keeps_alive(kind)
}

/// Every living or fallen unit, those in shelter included, each with the building it is in.
fn units(world: &GameWorld) -> impl Iterator<Item = (GameUnit, Option<EntityId>)> + '_ {
    let sheltered = world.buildings().flat_map(|building| {
        let id = building.id;
        let inside: Vec<_> = building.garrison.iter().map(|g| g.unit).collect();
        inside.into_iter().map(move |unit| (unit, Some(id)))
    });
    world.units().map(|unit| (unit, None)).chain(sheltered)
}

/// A Monk's convert goes on under a new id: the one the log knows it by, or its own if it is new.
fn before(world: &GameWorld, id: EntityId, known: impl Fn(&EntityId) -> bool) -> EntityId {
    std::iter::successors(Some(id), |id| world.converted_from(*id))
        .find(known)
        .unwrap_or(id)
}

/// Who did it, or whom it was taken from.
#[derive(Clone, Copy)]
enum By {
    Nobody,
    Realm(PlayerId),
    Attacker(EntityId),
}

impl EventLog {
    pub fn create(path: &Path, players: Vec<PlayerId>) -> std::io::Result<Self> {
        let file = GzEncoder::new(File::create(path)?, Compression::fast());
        Ok(Self {
            out: BufWriter::new(file),
            players,
            commands: BTreeMap::new(),
            known: BTreeMap::new(),
            fallen: Default::default(),
            standing: BTreeMap::new(),
            realms: BTreeMap::new(),
            conquests: 0,
            meetings: 0,
            all_met: false,
            last: None,
            names: KindNames::default(),
        })
    }

    /// Notes the orders applied since the last call and what changed in `world`.
    pub(super) fn observe(
        &mut self,
        world: &GameWorld,
        orders: Vec<AppliedOrder>,
    ) -> std::io::Result<()> {
        if self.last.is_none() {
            self.names = world.kind_names();
        }
        for order in &orders {
            let action = serde_json::from_str(&order.order).unwrap_or_default();
            if order.tick > 0 {
                let key = (order.player.0, HeadlessMatch::command_kind(&action));
                *self.commands.entry(key).or_default() += 1;
            }
            order::write(&mut self.out, order, action)?;
        }
        // A kingdom can fall on the very last tick, between two samples.
        for event in &world.conquest_events()[self.conquests..] {
            use aoe_core::ConquestKind::*;
            let what = match event.kind {
                SeatCaptured => "seat_captured",
                ManagerKilled => "manager_killed",
                KingKilled => "king_killed",
                KingdomTaken => "kingdom_taken",
            };
            let kind = self
                .known
                .get(&event.entity)
                .map(|(_, kind)| kind.name(&self.names).to_owned())
                .unwrap_or_default();
            self.event(
                event.tick * SECOND / u64::from(aoe_core::REFERENCE_HZ),
                event.loser,
                what,
                &kind,
                Some((event.entity, event.at)),
                event.attacker.map_or(By::Realm(event.winner), By::Attacker),
            )?;
            self.conquests += 1;
        }
        let tick = world.tick().0;
        if !self.all_met {
            if world.fog_disabled() {
                let logged: std::collections::BTreeSet<_> = world.meeting_pairs()[..self.meetings]
                    .iter()
                    .copied()
                    .collect();
                for player in self.players.clone() {
                    for other in world.met_realms(player) {
                        if !logged.contains(&(player.min(other), player.max(other))) {
                            self.event(tick, player, "met", "", None, By::Realm(other))?;
                        }
                    }
                }
                self.all_met = true;
            } else {
                for &(a, b) in &world.meeting_pairs()[self.meetings..] {
                    self.event(tick, a, "met", "", None, By::Realm(b))?;
                    self.event(tick, b, "met", "", None, By::Realm(a))?;
                }
                self.meetings = world.meeting_pairs().len();
            }
        }
        if self.last.is_some_and(|last| tick < last + SECOND) {
            return Ok(());
        }
        self.refresh(world);
        self.units(world, tick)?;
        self.buildings(world, tick)?;
        self.realms(world, tick)?;
        if self.last.is_none_or(|last| last / MINUTE != tick / MINUTE) {
            self.minute(world, tick / MINUTE)?;
        }
        self.last = Some(tick);
        Ok(())
    }

    /// An upgrade, or a Trebuchet set up, changes the kind of what is known already: a kill is
    /// told with the kind the attacker has now.
    fn refresh(&mut self, world: &GameWorld) {
        let units = units(world).map(|(unit, _)| (unit.id, Kind::Unit(unit.kind)));
        let buildings = world.buildings().map(|b| (b.id, Kind::Building(b.kind)));
        for (id, now) in units.chain(buildings) {
            if let Some((_, kind)) = self.known.get_mut(&id) {
                *kind = now;
            }
        }
    }

    /// One row of `events`: what happened to `which` of `player`, and who did it.
    fn event(
        &mut self,
        tick: u64,
        player: PlayerId,
        what: &str,
        kind: &str,
        which: Option<(EntityId, TileCoord)>,
        by: By,
    ) -> std::io::Result<()> {
        let which = which.map_or("\t\t".to_owned(), |(id, at)| {
            format!("{}\t{}\t{}", id.0, at.x, at.y)
        });
        let by = match by {
            By::Nobody => "\t\t".to_owned(),
            By::Realm(player) => format!("{}\t\t", player.0),
            By::Attacker(by) => match self.known.get(&by) {
                Some((owner, kind)) => {
                    format!("{}\t{}\t{}", owner.0, by.0, kind.name(&self.names))
                }
                None => format!("\t{}\t", by.0),
            },
        };
        write(
            &mut self.out,
            format_args!(
                "events\t{tick}\t{}\t{what}\t{kind}\t{which}\t{by}",
                player.0
            ),
        )
    }

    fn units(&mut self, world: &GameWorld, tick: u64) -> std::io::Result<()> {
        let mut died = Vec::new();
        for (unit, _) in units(world) {
            if !self.players.contains(&unit.player) {
                continue;
            }
            if unit.kind == UnitKind::Villager && unit.task == UnitTask::Idle && unit.hp > 0 {
                self.realms.entry(unit.player).or_default().idle += 1;
            }
            let old = before(world, unit.id, |id| self.known.contains_key(id));
            let before = self.known.get(&old).map(|(owner, _)| *owner);
            if before != Some(unit.player) {
                let kind = self.names.unit(unit.kind).to_owned();
                self.known
                    .insert(unit.id, (unit.player, Kind::Unit(unit.kind)));
                let (what, by) = match before {
                    Some(owner) => ("converted", By::Realm(owner)),
                    None if self.last.is_none() => ("start", By::Nobody),
                    None => ("trained", By::Nobody),
                };
                let which = Some((unit.id, tile(&unit)));
                self.event(tick, unit.player, what, &kind, which, by)?;
                if let Some(owner) = before {
                    let (which, to) = (Some((old, tile(&unit))), By::Realm(unit.player));
                    self.event(tick, owner, "taken", &kind, which, to)?;
                }
            }
            if unit.death_tick.is_some() && self.fallen.insert(unit.id) {
                died.push(unit);
            }
        }
        for unit in died {
            // Hunger, deletion and drowning leave an older hit or none.
            let died_at = unit.death_tick.map_or(tick, |at| at.0);
            let by = unit.last_hit.filter(|hit| hit.tick.0 + SECOND >= died_at);
            let kind = self.names.unit(unit.kind).to_owned();
            let by = by.map_or(By::Nobody, |hit| By::Attacker(hit.attacker));
            let which = Some((unit.id, tile(&unit)));
            self.event(died_at, unit.player, "lost", &kind, which, by)?;
        }
        Ok(())
    }

    fn buildings(&mut self, world: &GameWorld, tick: u64) -> std::io::Result<()> {
        let mut now = BTreeMap::new();
        let mut told = Vec::new();
        for building in world.buildings().filter(|b| b.hp > 0) {
            if !self.players.contains(&building.player) {
                continue;
            }
            let standing = Standing::of(&building, &self.names);
            let old = before(world, building.id, |id| self.standing.contains_key(id));
            let before = self.standing.remove(&old);
            let what = match &before {
                None if self.last.is_none() => Some("start"),
                None => Some(if standing.complete {
                    "built"
                } else {
                    "founded"
                }),
                Some(b) if b.owner != standing.owner => Some("captured"),
                Some(b) if standing.complete && !b.complete => Some("built"),
                Some(_) => None,
            };
            if let Some(what) = what {
                self.known
                    .insert(building.id, (standing.owner, Kind::Building(building.kind)));
                let which = (building.id, standing.at);
                let by = match before.filter(|b| b.owner != standing.owner) {
                    Some(b) => {
                        let to = By::Realm(standing.owner);
                        told.push((
                            b.owner,
                            "taken",
                            standing.kind.clone(),
                            (old, standing.at),
                            to,
                        ));
                        By::Realm(b.owner)
                    }
                    None => By::Nobody,
                };
                told.push((standing.owner, what, standing.kind.clone(), which, by));
            }
            now.insert(building.id, standing);
        }
        for (owner, what, kind, which, by) in told {
            self.event(tick, owner, what, &kind, Some(which), by)?;
        }
        for (id, gone) in std::mem::replace(&mut self.standing, now) {
            // One that nobody razed was deleted, or its foundation was given up.
            let (what, by) = world
                .razed_by(id)
                .map_or(("removed", By::Nobody), |by| ("lost", By::Attacker(by)));
            self.event(tick, gone.owner, what, &gone.kind, Some((id, gone.at)), by)?;
        }
        Ok(())
    }

    fn realms(&mut self, world: &GameWorld, tick: u64) -> std::io::Result<()> {
        let mut told = Vec::new();
        for economy in world.players().filter(|e| self.players.contains(&e.player)) {
            let realm = self.realms.entry(economy.player).or_default();
            let age = format!("{:?}", economy.age);
            if realm.age != age {
                told.push((economy.player, "age", age.clone()));
                realm.age = age;
            }
            let new = economy.researched & !realm.researched;
            realm.researched = economy.researched;
            for code in (0..128).filter(|bit| new >> bit & 1 == 1) {
                let name = aoe_simulation::Tech::from_code(code).map_or_else(
                    || code.to_string(),
                    |tech| world.technology_name(economy.player, tech),
                );
                told.push((economy.player, "researched", name));
            }
        }
        for (player, what, kind) in told {
            self.event(tick, player, what, &kind, None, By::Nobody)?;
        }
        Ok(())
    }

    /// Writes what is left. A log without this is cut short.
    pub fn finish(self) -> std::io::Result<()> {
        let encoder = self.out.into_inner().map_err(|error| error.into_error())?;
        encoder.finish()?.sync_all()
    }
}

impl Standing {
    fn of(building: &GameBuilding, names: &KindNames) -> Self {
        Self {
            owner: building.player,
            kind: names.building(building.kind).to_owned(),
            at: building.footprint.min,
            complete: building.is_complete(),
        }
    }
}

impl HeadlessMatch {
    /// Writes every event from now on to `path`; call `finish_events` after the last tick.
    pub async fn log_events(&self, path: &Path) -> Result<(), HeadlessError> {
        let players = self
            .gameplay
            .slot_infos()
            .await
            .into_iter()
            .map(|s| s.player);
        let log = EventLog::create(path, players.collect())
            .map_err(|error| HeadlessError(format!("event log: {error}")))?;
        self.gameplay.ai_seats.record_orders(true);
        *self.events.lock().await = Some(log);
        self.note_events().await
    }

    pub(super) async fn note_events(&self) -> Result<(), HeadlessError> {
        let mut events = self.events.lock().await;
        let Some(log) = events.as_mut() else {
            return Ok(());
        };
        let orders = self.gameplay.ai_seats.take_orders();
        self.gameplay
            .inspect_scale_world(|world| log.observe(world, orders))
            .await
            .map_err(|error| HeadlessError(format!("event log: {error}")))
    }

    /// The event log drains applied orders after every tick. Keep only the
    /// counts needed by a whole-game window, without retaining a second log.
    pub async fn event_commands(&self) -> Option<BTreeMap<(u16, &'static str), u64>> {
        self.events
            .lock()
            .await
            .as_ref()
            .map(|log| log.commands.clone())
    }

    pub async fn finish_events(&self) -> Result<(), HeadlessError> {
        match self.events.lock().await.take() {
            Some(log) => log
                .finish()
                .map_err(|error| HeadlessError(format!("event log: {error}"))),
            None => Ok(()),
        }
    }
}
