//! The ghost of an armed building under the pointer. Pieces of a line that do
//! not fit are red; the server skips those of a wall and lays the rest.
use super::*;
use aoe_rendering::{SceneUnit, SceneUnitKind, SceneUnitVisual};
use std::collections::BTreeSet;

#[inline(never)]
pub(crate) fn show(client: &Client, units: &mut Vec<SceneUnit>) {
    let Some((kind, fields::Aim { at, beside })) = client
        .village
        .placement
        .zip(client.pointer.and_then(|p| fields::aim(client, p)))
    else {
        super::super::building_panel::placement_update(&[], "");
        return;
    };
    if client.village.compound.is_some() {
        return camp(client, at, units);
    }
    let tiles = tiles(client, at).unwrap_or_default();
    let span = Span::new(client, kind, &tiles);
    let joined = wall_neighbours(client, kind, &tiles, &span);
    let wooden = kind == BuildingKind::Bridge
        && selected_of(client, |kind| kind == UnitKind::Engineer)
            .next()
            .is_some();
    for (index, &tile) in tiles.iter().enumerate() {
        let rect = footprint(client, kind, tile);
        let bridge = kind == BuildingKind::Bridge;
        let piece = bridge.then(|| building_ui::bridge_piece(&tiles, index));
        let legal = span.affordable && span.fits[index];
        let body = ghost(client, (kind, rect, piece), index, legal, &joined);
        units.push(if bridge {
            body.along_bridge(&tiles, index, wooden)
        } else {
            body
        });
    }
    let red = if span.affordable {
        tiles.len() - span.laid()
    } else {
        tiles.len()
    };
    super::super::building_panel::placement_update(
        &[
            f64::from(u8::from(span.valid())),
            tiles.len() as f64,
            red as f64,
            f64::from(reason(client, kind, &tiles, &span, beside)),
        ],
        "",
    );
}

/// The camp as a click would build it; what does not fit is red.
fn camp(client: &Client, at: TileCoord, units: &mut Vec<SceneUnit>) {
    let plan = compound::plan(client, at);
    let joined = compound::walls(&plan.sites);
    let sites = plan.sites.iter().map(|site| (site, true));
    let blocked = plan.blocked.iter().map(|site| (site, false));
    for (index, (site, legal)) in sites.chain(blocked).enumerate() {
        if let (Some(kind), Some(rect)) = (compound::kind_of(site.kind), compound::footprint(site))
        {
            units.push(ghost(client, (kind, rect, None), index, legal, &joined));
        }
    }
    let state = [
        f64::from(u8::from(!plan.sites.is_empty())),
        (plan.sites.len() + plan.blocked.len()) as f64,
        plan.blocked.len() as f64,
        0.0,
    ];
    super::super::building_panel::placement_update(&state, &compound::describe(&plan));
}

/// A building of `kind` on `rect`, its walls joined up with those on `joined`.
fn ghost(
    client: &Client,
    (kind, rect, bridge): (BuildingKind, TileRect, Option<SceneUnitKind>),
    index: usize,
    legal: bool,
    joined: &BTreeSet<TileCoord>,
) -> SceneUnit {
    let player = owner(client);
    let players = &client.village.players;
    let age = players
        .iter()
        .find(|p| p.player == player)
        .map_or(aoe_protocol::Age::Dark, |p| p.age);
    let position = [
        f64::from(rect.min.x + rect.max.x) / 2.0,
        f64::from(rect.min.y + rect.max.y) / 2.0,
    ];
    let body = SceneUnit {
        kind: bridge.unwrap_or_else(|| {
            SceneUnitKind::building(building_ui::age_sprite_slot(kind, 1000, false, age) as u8)
        }),
        id: EntityId((1 << 31) + index as u32),
        position,
        visual: SceneUnitVisual::new(false)
            .with_player(Some(player), player, client.team_colour, false)
            .with_ghost(legal),
        facing: building_ui::building_facing(kind, 1000, rect, |t| joined.contains(&t)),
        elevation_meters: map::elevation_at_world(client, position) as f32,
    };
    map::scene::preview_building(client, player, kind, body).unwrap_or(body)
}

/// Index of the hint in `web/interface/buildings.js`; 0 is the general one.
fn reason(
    client: &Client,
    kind: BuildingKind,
    tiles: &[TileCoord],
    span: &Span,
    beside: Option<fields::Beside>,
) -> u8 {
    let wet = |tile: Option<&TileCoord>| {
        tile.and_then(|t| map::terrain_tile(client, t.x, t.y))
            .is_some_and(|ground| ground.water != aoe_map::WaterKind::None)
    };
    if kind == BuildingKind::Farm {
        match beside {
            Some(fields::Beside::Full) => 8,
            Some(fields::Beside::Unknown) => 11,
            _ if !enabled(client, kind, 1) => 12,
            Some(fields::Beside::Free) => 9,
            None => 10,
        }
    } else if kind.is_wall() && span.valid() && span.laid() < tiles.len() {
        7
    } else if kind != BuildingKind::Bridge || span.valid() {
        0
    } else if tiles.len() < 2 {
        1
    } else if !span.geometry {
        2
    } else if wet(tiles.first()) {
        3
    } else if wet(tiles.last()) {
        4
    } else if !span.affordable {
        5
    } else {
        6
    }
}

/// What the ghosts of a wall join up with: the pieces that will be laid, and
/// the standing walls and gates they meet.
fn wall_neighbours(
    client: &Client,
    kind: BuildingKind,
    tiles: &[TileCoord],
    span: &Span,
) -> BTreeSet<TileCoord> {
    let (true, Some(&a), Some(&b)) = (kind.is_wall(), tiles.first(), tiles.last()) else {
        return BTreeSet::new();
    };
    let around = TileRect::new(
        TileCoord::new(a.x.min(b.x) - 1, a.y.min(b.y) - 1),
        TileCoord::new(a.x.max(b.x) + 2, a.y.max(b.y) + 2),
    );
    let standing = client
        .village
        .buildings
        .iter()
        .filter(|b| (b.kind == kind || b.kind.is_gate()) && meets(b.footprint, around))
        .flat_map(|b| {
            let r = b.footprint;
            (r.min.y..r.max.y)
                .flat_map(move |y| (r.min.x..r.max.x).map(move |x| TileCoord::new(x, y)))
        });
    let laid = tiles.iter().zip(&span.fits).filter(|(_, fits)| **fits);
    let mut joined = BTreeSet::new();
    joined.extend(laid.map(|(&tile, _)| tile).chain(standing));
    joined
}
