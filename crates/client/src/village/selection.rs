use aoe_core::{EntityId, PlayerId, ScreenPoint};
use aoe_protocol::{GameplayUnitState, UnitKind, UnitTask};
use std::{collections::BTreeSet, ops::Bound};

pub(super) fn owned_units(client: &super::Client) -> impl Iterator<Item = &GameplayUnitState> {
    let player = super::owner(client);
    client
        .selected
        .units
        .iter()
        .filter_map(|id| client.units.get(id))
        .filter(move |unit| unit.player == player && unit.hp > 0)
}

/// One own General is the whole selection: the command grid then shows his orders (#2012).
pub(in super::super) fn lone_general(client: &super::Client) -> bool {
    let mut units = owned_units(client);
    units
        .next()
        .is_some_and(|u| u.kind == aoe_protocol::UnitKind::General)
        && client.selected.units.len() == 1
}

/// The selected living units and sheep this player can order.
pub(in super::super) fn commanded(client: &super::Client) -> Vec<EntityId> {
    let player = super::owner(client);
    client
        .selected
        .units
        .iter()
        .copied()
        .filter(|id| {
            client
                .units
                .get(id)
                .is_some_and(|u| u.player == player && u.hp > 0)
                || client.village.animals.iter().any(|a| {
                    a.id == *id
                        && a.kind == aoe_protocol::AnimalKind::Sheep
                        && a.hp > 0
                        && a.owner == Some(player)
                })
        })
        .collect()
}

/// Updated only by authoritative snapshots, unit deltas and removals.
#[derive(Default)]
pub(crate) struct IdleFinder {
    ids: BTreeSet<EntityId>,
    last: Option<EntityId>,
}

impl IdleFinder {
    pub fn clear(&mut self) {
        // A camera subscription can replace its snapshot after every jump.
        // Keep the cycle cursor; Welcome/WorldReset replace the whole Village.
        self.ids.clear();
    }

    pub fn update(&mut self, unit: &GameplayUnitState, eligible: bool) {
        if eligible
            && unit.hp > 0
            && matches!(
                unit.task,
                UnitTask::Idle | UnitTask::Carrying | UnitTask::Moving
            )
            && !unit.moving
            && !unit.planning
            // A scout exploring by itself is idle only when it has nowhere left to go.
            && (!unit.auto_scout || unit.task == UnitTask::Idle)
            && unit.attack_target.is_none()
            && unit.hunt_target.is_none()
            && unit.gathering.is_none()
        {
            self.ids.insert(unit.id);
        } else {
            self.remove(unit.id);
        }
    }

    pub fn remove(&mut self, id: EntityId) {
        self.ids.remove(&id);
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn contains(&self, id: EntityId) -> bool {
        self.ids.contains(&id)
    }

    pub fn next(&mut self) -> Option<EntityId> {
        let next = self
            .last
            .and_then(|last| {
                self.ids
                    .range((Bound::Excluded(last), Bound::Unbounded))
                    .next()
                    .copied()
            })
            .or_else(|| self.ids.first().copied());
        self.last = next;
        next
    }
}

fn select_and_centre(client: &mut super::Client, ids: Vec<EntityId>, position: [f64; 2]) {
    super::construction::cancel(client);
    client.village.clear_move_cursor();
    client.village.unload_cursor = false;
    client.pointer = None;
    client.drag = None;
    client.selected.units(ids);
    crate::playground::game::map::center_on_world(client, position);
    let _ = client.canvas.focus();
}

pub(in super::super) fn idle(client: &mut super::Client, military: bool) {
    let finder = if military {
        &mut client.village.idle_military
    } else {
        &mut client.village.idle_villagers
    };
    let Some(id) = finder.next() else {
        return;
    };
    let Some(unit) = client.units.get(&id) else {
        return;
    };
    let position = unit.position.as_tiles();
    select_and_centre(client, vec![id], position);
}

/// The idle button (code 0/1 = villagers/military): a plain click cycles one
/// idle unit; Ctrl+click or double-click (`all`) selects every idle unit.
pub(in super::super) fn idle_button(client: &mut super::Client, military: bool, all: bool) {
    if all {
        idle_all(client, military);
    } else {
        idle(client, military);
    }
}

/// Ctrl+click / Ctrl+hotkey: select every idle unit of the kind at once and
/// centre on the first, so a right-click can send the whole group.
pub(in super::super) fn idle_all(client: &mut super::Client, military: bool) {
    let ids: Vec<EntityId> = {
        let finder = if military {
            &mut client.village.idle_military
        } else {
            &mut client.village.idle_villagers
        };
        let ids: Vec<EntityId> = finder.ids.iter().copied().collect();
        finder.last = ids.first().copied();
        ids
    };
    let Some(position) = ids
        .iter()
        .find_map(|id| client.units.get(id).map(|unit| unit.position.as_tiles()))
    else {
        return;
    };
    select_and_centre(client, ids, position);
}

#[derive(Default)]
pub(crate) struct Selection {
    pub units: Vec<EntityId>,
    pub resource_id: Option<u64>,
    pub building_id: Option<EntityId>,
    pub buildings: Vec<EntityId>,
}
impl Selection {
    pub fn building(&mut self, id: EntityId) {
        self.resource_id = None;
        self.units.clear();
        self.building_id = Some(id);
        self.buildings = vec![id];
    }
    pub fn units(&mut self, units: Vec<EntityId>) {
        self.resource_id = None;
        self.units = units;
        self.building_id = None;
        self.buildings.clear();
    }
    pub fn resource(&mut self, id: u64) {
        self.units.clear();
        self.building_id = None;
        self.buildings.clear();
        self.resource_id = Some(id);
    }
    pub fn toggle_unit(&mut self, id: EntityId) {
        self.resource_id = None;
        if let Some(index) = self.units.iter().position(|&unit| unit == id) {
            self.units.remove(index);
        } else {
            self.units.push(id);
        }
    }
    pub fn toggle_building(&mut self, id: EntityId) {
        self.resource_id = None;
        match self.buildings.binary_search(&id) {
            Ok(index) => {
                self.buildings.remove(index);
                if self.building_id == Some(id) {
                    self.building_id = self.buildings.first().copied();
                }
            }
            Err(index) => {
                self.buildings.insert(index, id);
                self.building_id = self.building_id.or(Some(id));
            }
        }
    }
    /// The selected ones of a list ordered by ID, in its order. Looks them up:
    /// a late match knows 180,000 buildings and this runs for every panel.
    pub fn buildings_in<'a>(
        &self,
        known: &'a [aoe_protocol::GameplayBuildingState],
    ) -> impl Iterator<Item = &'a aoe_protocol::GameplayBuildingState> + use<'a> {
        let mut ids = self.buildings.clone();
        ids.extend(self.building_id);
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().filter_map(move |id| {
            let at = known.binary_search_by_key(&id, |b| b.id).ok()?;
            Some(&known[at])
        })
    }
    pub fn has_building(&self, id: EntityId) -> bool {
        self.building_id == Some(id) || self.buildings.binary_search(&id).is_ok()
    }
    pub fn same_buildings(
        &mut self,
        candidates: impl IntoIterator<Item = (EntityId, PlayerId, aoe_protocol::BuildingKind, bool)>,
        owner: PlayerId,
        kind: aoe_protocol::BuildingKind,
        primary: EntityId,
    ) {
        self.units.clear();
        self.resource_id = None;
        self.buildings = candidates
            .into_iter()
            .filter_map(|(id, player, candidate, visible)| {
                (player == owner && candidate == kind && visible).then_some(id)
            })
            .collect();
        self.buildings.sort_unstable();
        self.buildings.dedup();
        self.building_id = self
            .buildings
            .binary_search(&primary)
            .is_ok()
            .then_some(primary)
            .or_else(|| self.buildings.first().copied());
    }
    pub fn same_kind(
        &mut self,
        candidates: impl IntoIterator<Item = (EntityId, PlayerId, UnitKind, bool)>,
        owner: PlayerId,
        kind: UnitKind,
    ) {
        self.units(
            candidates
                .into_iter()
                .filter_map(|(id, player, candidate, visible)| {
                    (player == owner && candidate == kind && visible).then_some(id)
                })
                .collect(),
        );
    }
}

pub(crate) fn box_members(
    candidates: impl IntoIterator<Item = (EntityId, PlayerId, ScreenPoint)>,
    owner: PlayerId,
    start: ScreenPoint,
    end: ScreenPoint,
) -> Vec<EntityId> {
    candidates
        .into_iter()
        .filter_map(|(id, player, p)| {
            (player == owner
                && p.x >= start.x.min(end.x)
                && p.x <= start.x.max(end.x)
                && p.y >= start.y.min(end.y)
                && p.y <= start.y.max(end.y))
            .then_some(id)
        })
        .collect()
}

/// Selection after a click on a unit portrait in the multi-selection panel,
/// as in AoE2 DE: a plain click keeps only that unit, Shift removes it, Ctrl
/// keeps only units of its type and Ctrl+Shift removes every unit of its type.
/// Type rules need the clicked unit's kind; an unknown kind changes nothing.
pub(crate) fn narrow_by_portrait<K: Copy + Eq>(
    selected: &[EntityId],
    clicked: EntityId,
    kind_of: impl Fn(EntityId) -> Option<K>,
    shift: bool,
    ctrl: bool,
) -> Vec<EntityId> {
    match (shift, ctrl) {
        (false, false) => vec![clicked],
        (true, false) => selected
            .iter()
            .copied()
            .filter(|id| *id != clicked)
            .collect(),
        (_, true) => {
            let Some(kind) = kind_of(clicked) else {
                return selected.to_vec();
            };
            selected
                .iter()
                .copied()
                .filter(|id| (kind_of(*id) == Some(kind)) != shift)
                .collect()
        }
    }
}

/// Job codes for the villager job tiles (#2000), shared with
/// `web/interface/selection/jobs.js`: 0 food, 1 wood, 2 gold, 3 stone,
/// 4 building, 5 idle. The resource is the carried load or the assigned
/// gathering job, whichever the HUD reports; a food job (farming, hunting,
/// shepherding, fishing) needs no load to count as food.
pub(crate) fn job_of(unit: &GameplayUnitState) -> u32 {
    use aoe_protocol::{ResourceKind, UnitTask};
    match unit.task {
        UnitTask::Building | UnitTask::Seeding => 4,
        UnitTask::Idle => 5,
        _ => {
            let food_job = matches!(
                unit.task,
                UnitTask::Farming | UnitTask::Hunting | UnitTask::Shepherding | UnitTask::Fishing
            );
            let resource = unit
                .carried
                .map(|load| load.kind)
                .or(unit.gathering)
                .or(unit.hunt_target.map(|_| ResourceKind::Food))
                .or(food_job.then_some(ResourceKind::Food));
            match resource {
                Some(ResourceKind::Food) => 0,
                Some(ResourceKind::Wood) => 1,
                Some(ResourceKind::Gold) => 2,
                Some(ResourceKind::Stone) => 3,
                None => 5,
            }
        }
    }
}

/// Keep only the selected villagers doing one job, for a click on a job tile.
pub(in super::super) fn by_job(client: &mut super::Client, job: u32) {
    let next: Vec<EntityId> = client
        .selected
        .units
        .iter()
        .copied()
        .filter(|id| {
            client.units.get(id).is_some_and(|unit| {
                unit.kind == UnitKind::Villager && unit.hp > 0 && job_of(unit) == job
            })
        })
        .collect();
    if !next.is_empty() {
        client.selected.units(next);
    }
}

pub(in super::super) fn portrait(
    client: &mut super::Client,
    clicked: EntityId,
    shift: bool,
    ctrl: bool,
) {
    if client.selected.has_building(clicked) {
        let next = narrow_by_portrait(
            &client.selected.buildings,
            clicked,
            |id| {
                client
                    .village
                    .buildings
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.kind)
            },
            shift,
            ctrl,
        );
        client.selected.building_id = next.first().copied();
        client.selected.buildings = next;
        if !shift {
            client.selected.units.clear();
        }
        return;
    }
    let next = narrow_by_portrait(
        &client.selected.units,
        clicked,
        |id| client.units.get(&id).map(|unit| unit.kind),
        shift,
        ctrl,
    );
    if shift {
        client.selected.units = next;
    } else {
        client.selected.units(next);
    }
}

/// Keep only the hurt units (hp below max) of the clicked unit's kind, for a
/// Ctrl-click on an army stack (#1996). Nothing changes when none is hurt.
fn keep_hurt_of_kind(client: &mut super::Client, clicked: EntityId) {
    let Some(kind) = client.units.get(&clicked).map(|unit| unit.kind) else {
        return;
    };
    let next: Vec<EntityId> = client
        .selected
        .units
        .iter()
        .copied()
        .filter(|id| {
            client
                .units
                .get(id)
                .is_some_and(|unit| unit.kind == kind && unit.hp > 0 && unit.hp < unit.max_hp)
        })
        .collect();
    if !next.is_empty() {
        client.selected.units(next);
    }
}

/// A click on a unit portrait or army stack. Bit 0 Shift, bit 1 by kind
/// (Ctrl on a token, the stack's own click), bit 2 only the hurt of that kind,
/// and `code >> 3` is 1 + the control-group digit to store the result in (Alt).
pub(in super::super) fn portrait_click(client: &mut super::Client, clicked: EntityId, code: u32) {
    if code & 4 != 0 {
        keep_hurt_of_kind(client, clicked);
    } else {
        portrait(client, clicked, code & 1 != 0, code & 2 != 0);
    }
    if code >> 3 > 0 {
        crate::playground::game::controls::groups::key(client, 20 + (code >> 3) - 1);
    }
}
