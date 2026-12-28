//! A small allowance around visible pixels, only after an exact miss.
use super::*;

const RADIUS: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Unit(EntityId, bool),
    Animal(EntityId),
    Tree(u64),
}

impl Target {
    fn priority(self) -> u8 {
        match self {
            Self::Unit(..) => 0,
            Self::Animal(_) => 1,
            Self::Tree(_) => 2,
        }
    }

    pub(super) fn actor(self) -> Option<(EntityId, bool, bool)> {
        match self {
            Self::Unit(id, enemy) => Some((id, false, enemy)),
            Self::Animal(id) => Some((id, true, false)),
            Self::Tree(_) => None,
        }
    }
}

struct Search {
    point: ScreenPoint,
    scale: [f64; 2],
    best: Option<(f64, Target)>,
}

impl Search {
    fn close(&self, [l, t, r, b]: [f64; 4]) -> bool {
        let [x, y] = self.scale.map(|s| s * RADIUS);
        self.point.x >= l - x
            && self.point.x <= r + x
            && self.point.y >= t - y
            && self.point.y <= b + y
    }

    // Keep integer backing offsets inside the disk. At the ends of each
    // scanline also sample its fractional intersection with the CSS radius.
    fn offer(&mut self, target: Target, mut hit: impl FnMut(ScreenPoint) -> bool) {
        let [sx, sy] = self.scale;
        let h = (sy * RADIUS).ceil() as i32;
        for y in -h..=h {
            let dy = f64::from(y).clamp(-sy * RADIUS, sy * RADIUS);
            let vertical = (dy / sy).powi(2);
            let limit = (RADIUS * RADIUS - vertical).max(0.0).sqrt() * sx;
            let w = limit.ceil() as i32;
            for x in -w..=w {
                let dx = f64::from(x).clamp(-limit, limit);
                let d = (dx / sx).powi(2) + vertical;
                if d == 0.0
                    || self
                        .best
                        .is_some_and(|(best, old)| (best, old.priority()) <= (d, target.priority()))
                {
                    continue;
                }
                let p = ScreenPoint {
                    x: self.point.x + dx,
                    y: self.point.y + dy,
                };
                if hit(p) {
                    self.best = Some((d, target));
                }
            }
        }
    }
}

pub(super) fn find(hover: &Hover<'_>) -> Option<Target> {
    let c = hover.client;
    let frame = &c.rendered_frame;
    if c.village.placement.is_some()
        || c.village.move_cursor
        || !frame.has_frame()
        || crate::playground::game::strategic::active(c)
        || hover.exact_actor().is_some()
        || hover.building().is_some()
        || hover.exact_resource().is_some()
    {
        return None;
    }
    let bodies = hover.bodies();
    let scene = &bodies.scene;
    let animation = frame.picking_animation(scene)?;
    let camera = bodies.camera;
    let scale = |backing: f64, css: i32| {
        if css > 0 {
            (backing / f64::from(css)).min(8.0)
        } else {
            1.0
        }
    };
    let mut search = Search {
        point: hover.point,
        best: None,
        scale: [
            scale(camera.viewport[0], c.canvas.client_width()),
            scale(camera.viewport[1], c.canvas.client_height()),
        ],
    };
    for (index, &unit) in frame.painted_units().iter().enumerate() {
        let Some(body) = frame
            .parts(index)
            .first()
            .filter(|body| search.close(body.bounds))
        else {
            continue;
        };
        let id = unit.id;
        let target = if let Some(u) = c.units.get(&id).filter(|u| u.hp > 0) {
            Target::Unit(id, super::super::diplomacy::attackable(c, u.player))
        } else if c
            .village
            .animals
            .iter()
            .any(|a| a.id == id && (a.hp > 0 || a.food_remaining > 0))
            || c.village
                .animal_sightings
                .hidden(&c.fog, &c.village.animals)
                .any(|a| a.id == id && (a.hp > 0 || a.food_remaining > 0))
        {
            Target::Animal(id)
        } else {
            continue;
        };
        let depth = aoe_rendering::scene_unit_depth(&c.art, unit);
        search.offer(target, |p| {
            body.hit(p)
                && aoe_rendering::surface_depth_at(&scene.triangles, p)
                    .is_none_or(|z| z <= depth + 1e-6)
        });
    }
    for tree in frame.picking_resources(scene)? {
        if tree.kind != 1 && tree.kind != aoe_rendering::SceneResource::CHOPPED_TREE {
            continue;
        }
        let pick =
            |p| aoe_rendering::scene_resource_pick(&c.art, tree, bodies.projection(), animation, p);
        let Some((bounds, _)) = pick(hover.point) else {
            continue;
        };
        if !search.close(bounds)
            || !c.resources.visible(tree.id)
            || c.fog.state(tree.position.map(|v| v.floor() as i32)) == 0
            || (aoe_map::ResourceNode::starting_from_id(tree.id).is_some()
                && !c.resources.starting_nodes().any(|n| n.id == tree.id))
        {
            continue;
        }

        let [l, t, r, b] = bounds;
        let depth = tree.position[0] + tree.position[1] + 2.0 * tree.elevation_meters;
        search.offer(Target::Tree(tree.id), |p| {
            p.x >= l
                && p.x <= r
                && p.y >= t
                && p.y <= b
                && pick(p).is_some_and(|(_, opaque)| opaque)
                && (c.map_content_hash.is_none()
                    || !aoe_rendering::cliff_face_in_front(&scene.triangles, p, depth))
        });
    }
    search.best.map(|(_, target)| target)
}

#[cfg(test)]
#[path = "near_tests.rs"]
mod tests;
