//! HUD-cadence summaries of the bounded, authorized client stream. Never a
//! per-frame scan or a client-side reconstruction of Captain membership.
use super::super::{Client, village};
use crate::strategic::ArmyKinds;
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::{BuildingKind, GameplayBuildingState, GameplayUnitState, UnitKind};
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(
    inline_js = "export function strategic_update(a, e, b, c, w, o, s, counts, sites, all, gone, crossings, commerce, seats, governed, watched) { const v = window.aoeNavigation?.strategic; v?.receive(a, e, crossings ? b : null, c, w, o, watched); v?.seats?.(seats); v?.cockpit?.(s, counts); v?.settlements?.(all ? sites : null, governed, all ? null : sites, gone); v?.commerce?.(commerce); }
export function strategic_felled(...tiles) { window.aoeNavigation?.strategic?.felled?.(...tiles); }
export function strategic_land(land, cell) { const v = window.aoeNavigation?.strategic; v?.holdings?.(land, cell); return !!v; }"
)]
extern "C" {
    fn strategic_felled(felled: &[i32], standing: &[i32], planted: &[i32], removed: &[i32]);
    fn strategic_land(land: &[f64], cell: f64) -> bool;
    fn strategic_update(
        armies: &[f64],
        economy: &[f64],
        bridges: &[f64],
        contacts: &[f64],
        workers: &[f64],
        orders: &[f64],
        summary: &[f64],
        counts: &[u32],
        sites: &[f64],
        all_sites: bool,
        gone: &[f64],
        crossings: bool,
        commerce: &[f64],
        seats: &[f64],
        governed: &[f64],
        watched: &[f64],
    );
}

/// Living, authorized sites. Completed crossings are carried by their own layer.
pub(in super::super) fn site_buildings<'a>(
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
) -> impl Iterator<Item = &'a GameplayBuildingState> {
    // Delivery already checked what the viewer knows, including remembered
    // buildings outside the detailed fog subscription.
    buildings.into_iter().filter(|b| is_site(b))
}

pub(in super::super) fn is_site(b: &GameplayBuildingState) -> bool {
    !(matches!(b.kind, BuildingKind::Bridge | BuildingKind::Road)
        && crate::strategic::far_crossing_visible(b.hp, b.construction))
        && crate::strategic::far_building_visible(b.hp, b.construction)
}

/// All sites are sent again after this long, in between only changed ones.
const SITES_REFRESH_MS: f64 = 2000.0;

fn all_due(village: &village::Village, now: f64) -> bool {
    let sent = village.sites_sent.get();
    sent.is_none_or(|at| now - at >= SITES_REFRESH_MS)
}

/// The buildings the far view draws otherwise in `after` than in `before`.
/// Damage, production and garrisons don't show there.
pub(in super::super) fn changed_sites(
    before: &[GameplayBuildingState],
    after: &[GameplayBuildingState],
) -> BTreeSet<EntityId> {
    // Snapshots and merged deltas are both ordered by building ID. Walk
    // them together so unchanged sites never need a second index.
    let drawn = |b: &GameplayBuildingState| {
        crate::strategic::far_building_visible(b.hp, b.construction).then(|| {
            let crossing = crate::strategic::far_crossing_visible(b.hp, b.construction);
            (b.player, b.kind, b.age, b.footprint, crossing)
        })
    };
    let mut changed = BTreeSet::new();
    let mut old = before.iter().peekable();
    for new in after {
        while let Some(removed) = old.next_if(|b| b.id < new.id) {
            if drawn(removed).is_some() {
                changed.insert(removed.id);
            }
        }
        let previous = old.next_if(|b| b.id == new.id).and_then(drawn);
        if previous != drawn(new) {
            changed.insert(new.id);
        }
    }
    changed.extend(old.filter(|b| drawn(b).is_some()).map(|b| b.id));
    changed
}

/// Keeps for the next update which of these buildings the far view must hear of.
pub(in super::super) fn note_sites(
    village: &village::Village,
    before: &[GameplayBuildingState],
    after: &[GameplayBuildingState],
) {
    let changed = changed_sites(before, after);
    let crossing = |b: &GameplayBuildingState| {
        matches!(b.kind, BuildingKind::Bridge | BuildingKind::Road) && changed.contains(&b.id)
    };
    if before.iter().chain(after).any(crossing) {
        village.crossings_due.set(true);
    }
    // Once all sites are due anyway no change is worth keeping: a page that
    // nobody looks at takes no update, and would keep them for hours.
    let mut due = village.sites_due.borrow_mut();
    if all_due(village, super::super::now()) {
        due.clear();
    } else {
        due.extend(changed);
    }
}

pub(in super::super) fn site_record(
    b: &GameplayBuildingState,
    owner: PlayerId,
    colour: [u8; 3],
) -> [f64; 10] {
    let art = crate::playground::game::map::scene::far_building_key(b);
    site_with_art(b, owner, colour, art)
}

fn site_with_art(
    b: &GameplayBuildingState,
    owner: PlayerId,
    colour: [u8; 3],
    art: i32,
) -> [f64; 10] {
    let [r, g, blue] = colour.map(u32::from);
    [
        f64::from(b.id.0),
        f64::from(b.footprint.min.x),
        f64::from(b.footprint.min.y),
        f64::from(b.footprint.max.x),
        f64::from(b.footprint.max.y),
        b.kind as u8 as f64,
        f64::from(r << 16 | g << 8 | blue),
        f64::from(u8::from(b.player == owner)),
        f64::from(art),
        f64::from(b.player.0),
    ]
}

// [id, world x/y, owned, selected, size (-1 unknown), state, stance,
//  first authoritative order x/y (NaN absent), actual counts * 5, portrait kind, RGB].
pub(in super::super) fn army_record(
    u: &GameplayUnitState,
    owner: PlayerId,
    selected: bool,
    destination: Option<[f64; 2]>,
    report: Option<&ArmyKinds>,
    colour: u32,
) -> Option<[f64; 17]> {
    if u.hp == 0 || u.kind != UnitKind::Captain {
        return None;
    }
    let owned = u.player == owner;
    let g = u.captain().filter(|_| owned);
    let p = u.position.as_tiles();
    let target = destination.filter(|_| owned).unwrap_or([f64::NAN; 2]);
    let mut v = [0.0; 17];
    v[..10].copy_from_slice(&[
        f64::from(u.id.0),
        p[0],
        p[1],
        f64::from(u8::from(owned)),
        f64::from(u8::from(selected)),
        g.map_or(-1.0, |g| f64::from(g.soldiers())),
        g.map_or(0.0, |g| g.state as u8 as f64),
        if owned { u.stance as u8 as f64 } else { -1.0 },
        target[0],
        target[1],
    ]);
    v[15] = g
        .and_then(|g| report?.complete_dominant(g.army_size))
        .unwrap_or(UnitKind::Captain) as u16 as f64;
    v[16] = f64::from(colour);
    if let Some(g) = g {
        for (out, n) in v[10..15].iter_mut().zip(g.counts) {
            *out = f64::from(n);
        }
    }
    Some(v)
}

/// Joins what each realm holds into the area the far view draws, while it is on
/// screen, and tells it which trees are gone. Land goes out only when it or its
/// colours changed: a large world has tens of thousands of runs.
pub(in super::super) fn refresh_ground(client: &mut Client) {
    if let Some(change) = client.resources.felled_change() {
        strategic_felled(
            &change.felled,
            &change.standing,
            &change.planted,
            &change.removed,
        );
    }
    if !super::active(client) && !client.landscape_cover.visible() {
        return;
    }
    let owner = village::mine(client);
    let watching = client.watching.spectator;
    let village = &mut client.village;
    if std::mem::take(&mut village.areas_due) {
        village.land = village.areas.refresh(
            &village.holdings,
            i32::from(village.holdings_cell.max(1)),
            owner,
            // A watcher has no walking zones of its own.
            if watching {
                Default::default()
            } else {
                village.zones.managed()
            },
        );
        village.land_sent = None;
    }
    let colours = (owner, client.team_colour);
    if village.land_sent == Some(colours) {
        return;
    }
    let land: Vec<f64> = village
        .land
        .iter()
        .flat_map(|s| {
            // Keep distinct land colours even when several seats share a stance.
            let colour = aoe_rendering::player_colour(s.player, owner, client.team_colour);
            [
                f64::from(s.x0),
                f64::from(s.y),
                f64::from(s.x1),
                crate::strategic::holding_key(s.player, colour),
            ]
        })
        .collect();
    if strategic_land(&land, f64::from(crate::strategic::areas::CELL)) {
        village.land_sent = Some(colours);
    }
}

pub(in super::super) fn update(client: &Client) {
    let owner = village::mine(client);
    // Whose sight a watcher borrows: those units are never lost from view.
    let sight = client.watching.spectator.then(|| village::owner(client));
    let mut captains = Vec::new();
    let mut membership = BTreeMap::<EntityId, ArmyKinds>::new();
    let mut contacts = Vec::new();
    let mut workers = Vec::new();
    let mut walking = Vec::new();
    let mut summary = vec![f64::NAN; 13];
    let player = client.village.players.iter().find(|p| p.player == owner);
    if let Some(p) = player {
        let s = p.stockpile;
        summary.copy_from_slice(&[
            f64::from(s.wood),
            f64::from(s.food),
            f64::from(s.gold),
            f64::from(s.stone),
            f64::from(p.population_used),
            f64::from(p.population_cap),
            p.recent_deliveries[1] as f64,
            p.recent_deliveries[0] as f64,
            p.recent_deliveries[2] as f64,
            p.recent_deliveries[3] as f64,
            p.held_tiles as f64,
            f64::from(p.held_share_ppm),
            f64::from(u8::from(client.village.holdings_cell <= 1)),
        ]);
    }
    for u in client.units.values() {
        let p = u.position.as_tiles();
        let own = u.player == owner;
        if !own && client.fog.state(p.map(|n| n.floor() as i32)) != 2 {
            continue;
        }
        if !own && Some(u.player) != sight {
            let sighting = if u.hp > 0 { p } else { [f64::NAN; 2] };
            // Bit 16 of the kind marks a fighting unit of a player at war with
            // the viewer: the only contacts that are reported as sighted.
            let hostile = !client.watching.spectator
                && village::diplomacy::at_war(client, u.player)
                && u.kind != UnitKind::Villager
                && village::orders::can_attack_move(u.kind);
            contacts.extend([
                f64::from(u.id.0),
                sighting[0],
                sighting[1],
                f64::from(u32::from(u.kind as u16) | if hostile { 1 << 16 } else { 0 }),
            ]);
        }
        if u.hp == 0 {
            continue;
        }
        if u.kind == UnitKind::Captain {
            captains.push(u);
        }
        if own
            && (u.kind == UnitKind::Governor
                || u.kind == UnitKind::Steward && u.home_castle.is_none())
        {
            walking.push(u);
        }
        if own && let Some(id) = u.commanded_by {
            membership.entry(id).or_default().add(u.kind);
        }
        if own && (u.managed_by.is_some() || u.kind == UnitKind::Steward) {
            workers.extend([
                f64::from(u.id.0),
                u.managed_by.map_or(-1.0, |id| f64::from(id.0)),
                village::hud::worker_resource(u).map_or(-1.0, |kind| kind as u8 as f64),
                f64::from(u8::from(client.village.idle_villagers.contains(u.id))),
                u.home_castle
                    .filter(|_| u.kind == UnitKind::Steward)
                    .map_or(-1.0, |id| f64::from(id.0)),
            ]);
        }
    }
    let armies: Vec<_> = captains
        .into_iter()
        .filter_map(|u| {
            let [r, g, b] = village::diplomacy::map_colour(client, u.player, owner).map(u32::from);
            army_record(
                u,
                owner,
                client.selected.units.contains(&u.id),
                None,
                membership.get(&u.id),
                r << 16 | g << 8 | b,
            )
        })
        .flatten()
        .collect();
    let mut economy = Vec::new();
    let mut bridges = Vec::new();
    let now = super::super::now();
    // Colours and pictures follow alliances and the art still loading.
    let all = all_due(&client.village, now);
    if all {
        client.village.sites_sent.set(Some(now));
    }
    let crossings = client.village.crossings_due.replace(false) || all;
    let due = client.village.sites_due.take();
    let buildings = client.village.buildings.as_slice();
    let mut gone = Vec::new();
    let sent: Vec<_> = if all {
        site_buildings(buildings).collect()
    } else {
        due.iter()
            .filter_map(|id| {
                let row = buildings.binary_search_by_key(id, |b| b.id).ok();
                let site = row.and_then(|row| site_buildings(&buildings[row..=row]).next());
                if site.is_none() {
                    gone.push(f64::from(id.0));
                }
                site
            })
            .collect()
    };
    // Thousands of known sites share the same few art bindings. Player,
    // type, age and gate orientation determine both art and team colour
    // within this call. No cache crosses a change in roster or diplomacy.
    let mut art = vec![None; if sent.is_empty() { 0 } else { 1024 }];
    let mut sites = Vec::with_capacity(10 * sent.len());
    for b in sent {
        let vertical = b.kind.is_gate() && b.footprint.height() > b.footprint.width();
        let key = (b.player, b.kind, b.age, vertical);
        let index = (usize::from(b.player.0) * 257 + b.kind as usize * 17 + b.age as usize) & 1023;
        let row = if let Some((cached, colour, sprite)) = art[index]
            && cached == key
        {
            site_with_art(b, owner, colour, sprite)
        } else {
            let colour = village::diplomacy::map_colour(client, b.player, owner);
            let record = site_record(b, owner, colour);
            art[index] = Some((key, colour, record[8] as i32));
            record
        };
        sites.extend_from_slice(&row);
    }
    let known = if crossings { buildings } else { &[] };
    for b in known {
        if !crate::strategic::far_crossing_visible(b.hp, b.construction) {
            continue;
        }
        match b.kind {
            BuildingKind::Bridge => {
                if let Some(span) = b.bridge_span {
                    crate::strategic::append_bridge_crossings(&mut bridges, span);
                }
            }
            BuildingKind::Road => bridges.extend([
                f64::from(b.footprint.min.x),
                f64::from(b.footprint.min.y),
                f64::from(b.footprint.max.x),
                f64::from(b.footprint.max.y),
                crate::strategic::road_tag(b.player == owner),
            ]),
            _ => {}
        }
    }
    let own: Vec<_> = village::own_buildings(client, owner).collect();
    for &b in &own {
        if b.kind != BuildingKind::TownCenter
            || !crate::strategic::far_building_visible(b.hp, b.construction)
        {
            continue;
        }
        let p = village::building_center(b);
        let garrison = b
            .garrison
            .iter()
            .find(|g| g.kind == UnitKind::Steward && g.hp > 0);
        let report = garrison.and_then(|g| g.steward);
        economy.extend([
            f64::from(b.id.0),
            p[0],
            p[1],
            f64::from(u8::from(client.selected.building_id == Some(b.id))),
            garrison.map_or(-1.0, |g| f64::from(g.id.0)),
            report.map_or(-1.0, |r| f64::from(r.managed)),
            report.map_or(-1.0, |r| f64::from(r.residents)),
            report.map_or(if garrison.is_some() { -2.0 } else { -1.0 }, |r| {
                r.wait as u8 as f64
            }),
        ]);
    }
    let mut orders = Vec::new();
    for q in client.village.move_queues.iter().filter(|q| {
        client
            .units
            .get(&q.entity_id)
            .is_some_and(|u| u.kind == UnitKind::Captain && u.player == owner)
    }) {
        if let Some(p) = q.destinations.first() {
            let p = p.as_tiles();
            orders.extend([f64::from(q.entity_id.0), p[0], p[1]]);
        }
    }
    let army = player.map(|p| {
        let mut counts = p.unit_counts;
        for (code, count) in counts.iter_mut().enumerate() {
            if *count > 0
                && aoe_simulation::army_class(aoe_simulation::UnitKind::CODES[code]).is_none()
            {
                *count = 0;
            }
        }
        counts
    });
    strategic_update(
        &armies,
        &economy,
        &bridges,
        &contacts,
        &workers,
        &orders,
        &summary,
        army.as_ref().map_or(&[], |counts| counts.as_slice()),
        &sites,
        all,
        &gone,
        crossings,
        &village::commerce::commerce(client),
        &super::seats::records(
            own.iter().copied(),
            &walking,
            owner,
            client.selected.building_id,
        ),
        &super::seats::governed(own.iter().copied(), owner),
        &super::seats::watched(
            client.streamed_region,
            [client.config.width_tiles, client.config.height_tiles],
        ),
    );
    village::production::army::offer(client);
    village::presentation::forces(client);
}
