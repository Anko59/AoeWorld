//! Presentation and input only; the server owns the village economy.
use super::Client;
use aoe_core::PlayerId;
use aoe_protocol::{GameplayBuildingState, GameplayPlayerState, UnitKind};

pub(super) mod automation;
pub(super) mod building_panel;
pub(super) mod commerce;
pub(super) mod construction;
#[path = "diplomacy/mod.rs"]
pub(super) mod diplomacy;
pub(super) mod garrison;
pub(super) mod hud;
pub(super) mod navy;
pub(super) mod orders;
pub(super) mod picking;
pub(super) mod presentation;
#[path = "production/mod.rs"]
pub(super) mod production;
pub(super) mod rally;
#[path = "relics/mod.rs"]
pub(super) mod relics;
pub(super) mod selection;
#[path = "selection/orders.rs"]
mod selection_orders;
#[path = "sightings/mod.rs"]
mod sightings;
pub(super) mod steward;
pub(super) mod waypoints;

#[derive(Default)]
pub(crate) struct Village {
    pub idle_villagers: selection::IdleFinder,
    pub idle_military: selection::IdleFinder,
    pub viewer: std::cell::Cell<Option<PlayerId>>,
    pub zones: steward::Zones,
    pub move_queues: Vec<aoe_protocol::MoveQueue>,
    pub players: Vec<GameplayPlayerState>,
    pub holdings: Vec<aoe_protocol::HoldingSpan>,
    pub holdings_cell: u8,
    /// Visible foreign men per 256th of the map: cell, player, commonest kind, count.
    pub forces: Vec<(u16, aoe_core::PlayerId, UnitKind, u32)>,
    /// The far view has yet to hear of those, or of another streamed region.
    pub forces_due: std::cell::Cell<bool>,
    /// The far view's area of each realm, redrawn when land or a zone changed.
    pub areas: crate::strategic::areas::Areas,
    pub areas_due: bool,
    pub land: Vec<aoe_protocol::HoldingSpan>,
    /// The viewer and team colouring the far view last got its land with.
    pub land_sent: Option<(aoe_core::PlayerId, [u8; 3])>,
    pub buildings: Vec<GameplayBuildingState>,
    /// When (ms) the far view last got all buildings, those it has yet to hear
    /// of since, and whether a road or bridge is among them.
    pub sites_sent: std::cell::Cell<Option<f64>>,
    pub sites_due: std::cell::RefCell<std::collections::BTreeSet<aoe_core::EntityId>>,
    pub crossings_due: std::cell::Cell<bool>,
    /// Where the buildings of a player stand in a list of this length.
    pub own_rows: std::cell::RefCell<Option<(PlayerId, usize, std::rc::Rc<[u32]>)>>,
    /// What the player lately ordered away, at which tick.
    pub deleted: std::collections::BTreeMap<aoe_core::EntityId, u64>,
    /// The owner's newest hierarchy alerts, oldest first: the report feed reads these.
    pub hierarchy_alerts: Vec<aoe_protocol::HierarchyAlert>,
    pub tick: u64,
    pub pending_training: production::PendingTraining,
    /// Far-view build orders not yet acknowledged, with the villagers each names.
    pub pending_far_builds: std::collections::BTreeMap<u64, usize>,
    /// Far-view build orders accepted and refused since none was pending.
    pub far_builds_answered: [usize; 2],
    pub last_hud: f64,
    pub next_markers: f64,
    pub move_cursor: bool,
    pub garrison_cursor: bool,
    pub unload_cursor: bool,
    pub formation: aoe_core::Formation,
    pub attack_move: bool,
    pub patrol_move: bool,
    /// The next click sets the selected Captain’s objective.
    pub captain_pacify: bool,
    /// A manager's order waiting for its place to be clicked (`steward/targeting.rs`).
    pub role_order: Option<(u32, (Vec<aoe_core::EntityId>, Option<aoe_core::EntityId>))>,
    pub hovered_resource: std::cell::Cell<Option<u64>>,
    pub focused: bool,
    pub placement: Option<aoe_protocol::BuildingKind>,
    /// The war camps the player laid out, as the server keeps them.
    pub camps: aoe_core::Camps,
    /// The war camp or other group armed with `placement`, laid out around the click.
    pub compound: Option<construction::compound::Compound>,
    /// Orders of a placed camp beyond what the server takes at once.
    pub unsent_camp: std::collections::VecDeque<construction::compound::Unsent>,
    pub repeat_placement: bool,
    /// Shift is held, as the last key or pointer event told.
    pub shift: bool,
    /// Farms ordered since this placement began; the server may not show them yet.
    pub fields_ordered: Vec<aoe_core::TileCoord>,
    pub far_placement: bool,
    pub wall_start: Option<aoe_core::TileCoord>,
    /// Last known state and the ticks from destruction to expiry (exclusive).
    pub rubble: Vec<(GameplayBuildingState, std::ops::Range<u64>)>,
    /// When the last fallen building fell that the page was told of.
    pub collapses_told: std::cell::Cell<u64>,
    pub relics: Option<aoe_protocol::RelicView>,
    diplomacy: diplomacy::Diplomacy,
    pub animals: Vec<aoe_protocol::AnimalState>,
    pub animal_sightings: sightings::Sightings<aoe_protocol::AnimalState>,
    pub relic_sightings: sightings::Sightings<aoe_protocol::GroundRelic>,
    /// The sightings of the view not shown: seeing everything keeps its own, so
    /// the player's memory stays as it was.
    other_sightings: (
        sightings::Sightings<aoe_protocol::AnimalState>,
        sightings::Sightings<aoe_protocol::GroundRelic>,
    ),
    pub animal_revision: u64,
    pub sightings_owner: Option<(u64, aoe_core::EntityId)>,
    /// Set between a new connection to the same seat and its first picture:
    /// the units the player had when the last connection ended.
    pub groups_held: Option<Vec<aoe_core::EntityId>>,
    /// Every boar the server told of, and what his villagers hunted: the
    /// animals are told near the camera only. No id is used twice.
    pub game: std::collections::BTreeSet<aoe_core::EntityId>,
    pub wildlife_tick: u64,
    pub projectiles: Vec<aoe_protocol::ProjectileState>,
    pub projectile_particles: std::collections::BTreeMap<u64, aoe_protocol::ProjectileState>,
    pub projectile_tick: u64,
    /// Launch tick of each visible shooter's newest shot, to time its release.
    pub last_shot: std::collections::HashMap<aoe_core::EntityId, u64>,
    pub gate_art: std::cell::RefCell<crate::building_ui::GateArt>,
}

impl Village {
    pub fn destruction_times(&self, live: f64, tick_hz: u32) -> impl Iterator<Item = (u32, f64)> {
        let hz = f64::from(tick_hz.max(1));
        self.rubble
            .iter()
            .map(move |(b, life)| (b.id.0, (live - life.start as f64).max(0.0) * 1000.0 / hz))
    }

    pub(crate) fn knows_ground_relic(&self, id: aoe_core::EntityId) -> bool {
        self.relics
            .as_ref()
            .is_some_and(|view| view.ground.binary_search_by_key(&id, |r| r.id).is_ok())
    }

    pub fn clear_move_cursor(&mut self) {
        self.move_cursor = false;
        self.attack_move = false;
        self.patrol_move = false;
        self.captain_pacify = false;
        self.role_order = None;
    }

    /// The view changed between the player's own and everything.
    pub(crate) fn swap_sightings(&mut self) {
        std::mem::swap(&mut self.animal_sightings, &mut self.other_sightings.0);
        std::mem::swap(&mut self.relic_sightings, &mut self.other_sightings.1);
        // The map counts of the other view come right after its fog.
        self.forces.clear();
    }

    pub fn remember_animals(&mut self, animals: Vec<aoe_protocol::AnimalState>) {
        let boars = animals.iter().filter(|animal| animal.kind.is_quarry());
        self.game.extend(boars.map(|animal| animal.id));
        self.animal_sightings.observe(&animals);
        self.animals = animals;
    }

    pub fn remember_prey(&mut self, owner: PlayerId, unit: &aoe_protocol::GameplayUnitState) {
        if unit.player == owner && crate::alerts::hunting(unit) {
            self.game.extend(unit.hunt_target);
        }
    }

    pub fn remember_idle(&mut self, owner: PlayerId, unit: &aoe_protocol::GameplayUnitState) {
        // The idle villager button finds idle Fishing Ships too.
        self.idle_villagers.update(
            unit,
            unit.player == owner && matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip),
        );
        self.idle_military.update(
            unit,
            unit.player == owner
                && !matches!(
                    unit.kind,
                    UnitKind::Villager
                        | UnitKind::Engineer
                        | UnitKind::FishingShip
                        | UnitKind::TransportShip
                ),
        );
    }
}

/// A player's buildings, by ID. Each panel asks for them, so their places in
/// the list are kept until a building comes, goes or changes hands.
pub(super) fn own_buildings(
    client: &Client,
    player: PlayerId,
) -> impl Iterator<Item = &GameplayBuildingState> {
    let known = client.village.buildings.as_slice();
    let mut kept = client.village.own_rows.borrow_mut();
    let rows = match &*kept {
        // Nobody owns none, and leaves a player's kept places as they are.
        _ if player == NOBODY => Default::default(),
        Some((of, length, rows)) if *of == player && *length == known.len() => rows.clone(),
        _ => {
            let own = known.iter().enumerate().filter(|(_, b)| b.player == player);
            let rows: std::rc::Rc<[u32]> = own.map(|(at, _)| at as u32).collect();
            *kept = Some((player, known.len(), rows.clone()));
            rows
        }
    };
    (0..rows.len()).map(move |at| &known[rows[at] as usize])
}

#[inline(never)]
pub(super) fn owner(client: &Client) -> PlayerId {
    let player = client
        .watching
        .player()
        .or_else(|| Some(client.units.get(&client.primary?)?.player))
        // The primary scout may be inside a Castle and absent from map units.
        // Gameplay economies are filtered to the viewer's own player.
        .or_else(|| client.village.players.first().map(|p| p.player));
    if let Some(player) = player {
        client.village.viewer.set(Some(player));
    }
    player
        .or_else(|| client.village.viewer.get())
        .unwrap_or(PlayerId(0))
}

pub(super) const NOBODY: PlayerId = PlayerId(u16::MAX);

/// The player this page marks, tints and addresses as its own. A page that
/// only watches (spectator, recording, film) has none, so all realms look
/// alike; `owner` still names whose view and figures it receives.
pub(super) fn mine(client: &Client) -> PlayerId {
    if client.watching.spectator {
        NOBODY
    } else {
        owner(client)
    }
}

pub(super) fn building_center(building: &GameplayBuildingState) -> [f64; 2] {
    [
        f64::from(building.footprint.min.x) + f64::from(building.footprint.width()) / 2.0,
        f64::from(building.footprint.min.y) + f64::from(building.footprint.height()) / 2.0,
    ]
}

#[cfg(test)]
mod tests;
