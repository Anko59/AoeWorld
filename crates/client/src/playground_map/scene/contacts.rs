//! Ground contacts of one mesh. They live in world coordinates, so moving the
//! camera never rebuilds them.
use aoe_rendering::{ProjectedSurfaceTriangle, WorldKeyIndex};

#[derive(Default)]
pub(super) struct Contacts {
    pub(super) keys: WorldKeyIndex,
    pub(super) buckets: Vec<Vec<usize>>,
    pub(super) width: f64,
    /// Lowest and highest ground, never above or below the sea's level.
    pub(super) range: [f64; 2],
}

impl Contacts {
    pub(super) fn new(triangles: &[ProjectedSurfaceTriangle]) -> Self {
        let width = triangles
            .iter()
            .filter(|triangle| !triangle.skirt())
            .map(|triangle| {
                let (min, max) = bounds(triangle);
                (max[0] - min[0]).max(max[1] - min[1])
            })
            // A fine mesh only needs nearby tiles for a ground contact.
            // Keep the full face span as a lower bound at coarser zooms.
            .fold(2.0_f64, f64::max);
        let mut range = [0.0_f64; 2];
        let mut keys = WorldKeyIndex::default();
        let mut buckets = Vec::<Vec<usize>>::new();
        for (index, triangle) in triangles.iter().enumerate().filter(|(_, t)| !t.skirt()) {
            let source = triangle.source_ground_points().into_iter().flatten();
            for [_, _, z] in triangle.points.iter().map(|p| p.world).chain(source) {
                range = [range[0].min(z), range[1].max(z)];
            }
            let (min, max) = bounds(triangle);
            for y in bucket(min[1], width)..=bucket(max[1], width) {
                for x in bucket(min[0], width)..=bucket(max[0], width) {
                    let slot = keys.entry([x, y]);
                    if slot == buckets.len() {
                        buckets.push(Vec::new());
                    }
                    buckets[slot].push(index);
                }
            }
        }
        // World XY corners are integral, and bucket width covers each triangle
        // on both axes: at most four touched buckets per displayed triangle.
        debug_assert!(
            buckets.iter().map(Vec::len).sum::<usize>() <= triangles.len().saturating_mul(4)
        );
        Self {
            keys,
            buckets,
            width,
            range,
        }
    }

    /// Query the ground contact surface, including its current LOD. Cosmetic
    /// cliff rims never change eligible ground's source contact coordinates.
    /// Spatial buckets avoid scanning the full mesh for every tree or unit.
    pub(super) fn height(
        &self,
        triangles: &[ProjectedSurfaceTriangle],
        world: [f64; 2],
    ) -> Option<f64> {
        let key = [bucket(world[0], self.width), bucket(world[1], self.width)];
        let indices = self.buckets.get(self.keys.get(key)?)?;
        if let Some(height) = indices
            .iter()
            .find_map(|&index| triangle_height(triangles[index].source_ground_points()?, world))
        {
            return Some(height);
        }
        indices
            .iter()
            .find_map(|&index| triangle_height(triangles[index].points.map(|p| p.world), world))
    }

    pub(super) fn resident_bytes(&self) -> usize {
        self.keys.resident_bytes()
            + self.buckets.capacity() * size_of::<Vec<usize>>()
            + self
                .buckets
                .iter()
                .map(|b| b.capacity() * size_of::<usize>())
                .sum::<usize>()
    }
}

pub(super) fn triangle_height(points: [[f64; 3]; 3], world: [f64; 2]) -> Option<f64> {
    let [a, b, c] = points;
    let denominator = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if denominator.abs() < f64::EPSILON {
        return None;
    }
    let first =
        ((b[1] - c[1]) * (world[0] - c[0]) + (c[0] - b[0]) * (world[1] - c[1])) / denominator;
    let second =
        ((c[1] - a[1]) * (world[0] - c[0]) + (a[0] - c[0]) * (world[1] - c[1])) / denominator;
    let third = 1.0 - first - second;
    (first >= -1e-7 && second >= -1e-7 && third >= -1e-7)
        .then_some(first * a[2] + second * b[2] + third * c[2])
}

pub(super) fn bucket(value: f64, width: f64) -> i32 {
    (value / width).floor() as i32
}

pub(super) fn bounds(triangle: &ProjectedSurfaceTriangle) -> ([f64; 2], [f64; 2]) {
    triangle
        .points
        .iter()
        .map(|p| p.world)
        .chain(triangle.source_ground_points().into_iter().flatten())
        .fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(mut min, mut max), p| {
                for axis in 0..2 {
                    min[axis] = min[axis].min(p[axis]);
                    max[axis] = max[axis].max(p[axis]);
                }
                (min, max)
            },
        )
}
