//! `ai-games --events`: everything that happened in a game, for the league's authors to query
//! (docs/ai-league.md). A second of game time apart it compares the world with what it was; the
//! game itself never notices. One table a row kind, columns by tabs, the first column its name.
mod order;
#[cfg(test)]
mod tests;

use super::{HeadlessError, HeadlessMatch};
use crate::gameplay_match::AppliedOrder;
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_simulation::{BuildingKind, GameBuilding, GameUnit, GameWorld, UnitKind, UnitTask};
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

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unit(kind) => write!(f, "{kind:?}"),
            Self::Building(kind) => write!(f, "{kind:?}"),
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
    /// Kind and owner of every unit and building there ever was, to name an attacker that is gone.
    known: BTreeMap<EntityId, (PlayerId, Kind)>,
    fallen: std::collections::BTreeSet<EntityId>,
    standing: BTreeMap<EntityId, Standing>,
    realms: BTreeMap<PlayerId, Realm>,
    last: Option<u64>,
}

fn write(out: &mut Out, row: std::fmt::Arguments<'_>) -> std::io::Result<()> {
    out.write_fmt(row)?;
    out.write_all(b"\n")
}

fn tile(unit: &GameUnit) -> TileCoord {
    unit.position.tile_floor()
}

fn is_soldier(kind: UnitKind) -> bool {
    kind != UnitKind::Villager && crate::gameplay_match::result::keeps_alive(kind)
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
            known: BTreeMap::new(),
            fallen: Default::default(),
            standing: BTreeMap::new(),
            realms: BTreeMap::new(),
            last: None,
        })
    }

    /// Notes the orders applied since the last call and what changed in `world`.
    pub(super) fn observe(
        &mut self,
        world: &GameWorld,
        orders: Vec<AppliedOrder>,
    ) -> std::io::Result<()> {
        for order in &orders {
            order::write(&mut self.out, order)?;
        }
        let tick = world.tick().0;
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
                Some((owner, kind)) => format!("{}\t{}\t{kind}", owner.0, by.0),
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
            let before = self.known.get(&unit.id).map(|(owner, _)| *owner);
            if before != Some(unit.player) {
                let kind = format!("{:?}", unit.kind);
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
                    let to = By::Realm(unit.player);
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
            let kind = format!("{:?}", unit.kind);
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
            let standing = Standing::of(&building);
            let before = self.standing.remove(&building.id);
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
                        told.push((b.owner, "taken", standing.kind.clone(), which, to));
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
                let name = aoe_sdk::Tech::from_code(code)
                    .map_or_else(|| code.to_string(), |tech| format!("{tech:?}"));
                told.push((economy.player, "researched", name));
            }
        }
        for (player, what, kind) in told {
            self.event(tick, player, what, &kind, None, By::Nobody)?;
        }
        Ok(())
    }

    /// The state of the whole game at a full minute: every realm, unit and building, and which
    /// foreign ones each realm sees at that moment.
    fn minute(&mut self, world: &GameWorld, minute: u64) -> std::io::Result<()> {
        let mut out = Vec::new();
        let living = crate::gameplay_match::result::living(world, &self.players, SECOND as u32);
        for player in self.players.clone() {
            let alive = living.contains(&player);
            let realm = self.realms.entry(player).or_default();
            if realm.alive && !alive {
                out.push(player);
            }
            realm.alive = alive;
        }
        for player in out {
            self.event(world.tick().0, player, "out", "", None, By::Nobody)?;
        }
        let mut counts: BTreeMap<PlayerId, [u32; 3]> = BTreeMap::new();
        let mut all = Vec::new();
        for (unit, inside) in units(world) {
            if unit.hp == 0 || !self.players.contains(&unit.player) {
                continue;
            }
            let count = counts.entry(unit.player).or_default();
            if unit.kind == UnitKind::Villager {
                count[0] += 1;
                count[1] += u32::from(unit.task == UnitTask::Idle);
            }
            count[2] += u32::from(is_soldier(unit.kind));
            let at = tile(&unit);
            let optional = |id: Option<EntityId>| id.map_or(String::new(), |id| id.0.to_string());
            write(
                &mut self.out,
                format_args!(
                    "units\t{minute}\t{}\t{}\t{:?}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}",
                    unit.player.0,
                    unit.id.0,
                    unit.kind,
                    unit.task,
                    at.x,
                    at.y,
                    unit.hp,
                    unit.max_hp,
                    optional(unit.attack_target),
                    optional(inside),
                ),
            )?;
            if inside.is_none() {
                all.push(unit);
            }
        }
        for building in world.buildings().filter(|b| b.hp > 0) {
            if !self.players.contains(&building.player) {
                continue;
            }
            let queue: Vec<_> = building
                .queued_units()
                .map(|kind| format!("{kind:?}"))
                .chain(
                    building
                        .queued_technologies()
                        .map(|tech| format!("{tech:?}")),
                )
                .collect();
            write(
                &mut self.out,
                format_args!(
                    "buildings\t{minute}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    building.player.0,
                    building.id.0,
                    building.kind,
                    building.footprint.min.x,
                    building.footprint.min.y,
                    building.hp,
                    building.max_hp,
                    building.progress_permille() / 10,
                    building.garrison.len(),
                    queue.join(" "),
                ),
            )?;
        }
        for economy in world.players().filter(|e| self.players.contains(&e.player)) {
            let stock = economy.stockpile;
            let [villagers, idle, soldiers] =
                counts.get(&economy.player).copied().unwrap_or_default();
            let realm = self.realms.entry(economy.player).or_default();
            let income: u64 = world.recent_deliveries(economy.player).iter().sum();
            write(
                &mut self.out,
                format_args!(
                    "realms\t{minute}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{villagers}\t{idle}\t{}\t{soldiers}\t{income}",
                    economy.player.0,
                    u8::from(realm.alive),
                    economy.age,
                    stock.food,
                    stock.wood,
                    stock.gold,
                    stock.stone,
                    economy.population_used,
                    economy.population_cap,
                    std::mem::take(&mut realm.idle),
                ),
            )?;
        }
        self.seen(world, minute, &all)
    }

    fn seen(&mut self, world: &GameWorld, minute: u64, all: &[GameUnit]) -> std::io::Result<()> {
        let buildings: Vec<_> = world
            .buildings()
            .filter(|b| b.hp > 0 && self.players.contains(&b.player))
            .collect();
        for &player in &self.players {
            if !self.realms.get(&player).is_some_and(|realm| realm.alive) {
                continue;
            }
            // Of one owner and kind in one area of 16 tiles: how many, and where the first is.
            let mut groups: BTreeMap<(PlayerId, String, i32, i32), (u32, TileCoord)> =
                BTreeMap::new();
            let mut see = |owner, kind: Kind, at: TileCoord| {
                let key = (owner, kind.to_string(), at.x / 16, at.y / 16);
                groups.entry(key).or_insert((0, at)).0 += 1;
            };
            for unit in all.iter().filter(|unit| unit.player != player) {
                if world.unit_visible_to(player, unit.id) {
                    see(unit.player, Kind::Unit(unit.kind), tile(unit));
                }
            }
            for b in buildings.iter().filter(|b| b.player != player) {
                if world.building_entity_visible_to(player, b.id) {
                    see(b.player, Kind::Building(b.kind), b.footprint.min);
                }
            }
            for ((owner, kind, _, _), (count, at)) in groups {
                write(
                    &mut self.out,
                    format_args!(
                        "seen\t{minute}\t{}\t{}\t{kind}\t{count}\t{}\t{}",
                        player.0, owner.0, at.x, at.y
                    ),
                )?;
            }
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
    fn of(building: &GameBuilding) -> Self {
        Self {
            owner: building.player,
            kind: format!("{:?}", building.kind),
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

    pub async fn finish_events(&self) -> Result<(), HeadlessError> {
        match self.events.lock().await.take() {
            Some(log) => log
                .finish()
                .map_err(|error| HeadlessError(format!("event log: {error}"))),
            None => Ok(()),
        }
    }
}
