//! Bounded display projection of the exact chunk runs. The client can draw
//! this without fetching the simulation's terrain or any per-tile ownership.
use super::*;

const MAX_VIEW_AXIS: i32 = 768;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvinceView {
    pub samples: u16,
    /// Collinear segments in sample-grid coordinates.
    pub borders: Vec<[u16; 4]>,
    /// Run-length province ids of the sample grid in row-major order, as
    /// `[id, length]`; id 0 is water or no province. The runs sum to `samples`².
    pub cells: Vec<[u64; 2]>,
    pub labels: Vec<ProvinceLabel>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvinceLabel {
    pub at: TileCoord,
    pub area: u32,
    pub name: String,
}

impl ProvinceAtlas {
    pub fn view(&self) -> ProvinceView {
        let samples = self.side.min(MAX_VIEW_AXIS);
        let mut cells = vec![0u32; (samples * samples) as usize];
        let axis: Vec<_> = (0..samples)
            .map(|i| (2 * i + 1) * self.side / (2 * samples))
            .collect();
        let chunks = (self.side + CHUNK_TILES - 1) / CHUNK_TILES;
        for (index, province) in self.provinces.iter().enumerate() {
            for run in &province.runs {
                let x = run.chunk as i32 % chunks * CHUNK_TILES;
                let y = run.chunk as i32 / chunks * CHUNK_TILES;
                let start = i32::from(run.start);
                let end = start + i32::from(run.len);
                let y_start = axis.partition_point(|sample| *sample < y + start / CHUNK_TILES);
                let y_end = axis.partition_point(|sample| *sample <= y + (end - 1) / CHUNK_TILES);
                for (cy, &tile_y) in axis.iter().enumerate().take(y_end).skip(y_start) {
                    let row = (tile_y - y) * CHUNK_TILES;
                    let first = x + (start - row).max(0);
                    let last = x + (end - row).min(CHUNK_TILES);
                    let a = axis.partition_point(|sample| *sample < first);
                    let b = axis.partition_point(|sample| *sample < last);
                    let at = cy * samples as usize;
                    cells[at + a..at + b].fill(index as u32 + 1);
                }
            }
        }
        let borders = make_borders(&cells, samples);
        let mut runs: Vec<[u64; 2]> = Vec::new();
        for &cell in &cells {
            let id = if cell == 0 {
                0
            } else {
                self.provinces[cell as usize - 1].id
            };
            match runs.last_mut() {
                Some(last) if last[0] == id => last[1] += 1,
                _ => runs.push([id, 1]),
            }
        }
        // Keep the most substantial regions in each display cell. This
        // controls label density even when the map has millions of regions.
        let stride = 8;
        let label_columns = (samples + stride - 1) / stride;
        let mut labels = vec![None; (label_columns * label_columns) as usize];
        for province in &self.provinces {
            let at = province.centre;
            let col = at.x * samples / self.side / stride;
            let row = at.y * samples / self.side / stride;
            let cell = &mut labels[(row * label_columns + col) as usize];
            if cell.is_none_or(|old: &Province| province.area > old.area) {
                *cell = Some(province);
            }
        }
        let mut labels: Vec<_> = labels.into_iter().flatten().collect();
        labels.sort_unstable_by_key(|p| (std::cmp::Reverse(p.area), p.id));
        ProvinceView {
            samples: samples as u16,
            borders,
            cells: runs,
            labels: labels
                .into_iter()
                .map(|province| ProvinceLabel {
                    at: province.centre,
                    area: province.area,
                    name: name(province.id),
                })
                .collect(),
        }
    }
}

fn make_borders(cells: &[u32], side: i32) -> Vec<[u16; 4]> {
    let cell = |x, y| {
        if x < 0 || y < 0 || x >= side || y >= side {
            0
        } else {
            cells[(y * side + x) as usize]
        }
    };
    let mut borders = Vec::new();
    for vertical in [false, true] {
        for line in 0..=side {
            let mut start = None;
            for step in 0..=side {
                let boundary = if vertical {
                    cell(line - 1, step) != cell(line, step)
                } else {
                    cell(step, line - 1) != cell(step, line)
                };
                match (start, boundary) {
                    (None, true) => start = Some(step),
                    (Some(begin), false) => {
                        let (line, begin, end) = (line as u16, begin as u16, step as u16);
                        borders.push(if vertical {
                            [line, begin, line, end]
                        } else {
                            [begin, line, end, line]
                        });
                        start = None;
                    }
                    _ => {}
                }
            }
        }
    }
    borders
}

fn name(id: u64) -> String {
    const START: [&str; 24] = [
        "Al", "An", "Ar", "Be", "Bel", "Car", "Dar", "Dor", "El", "Fal", "Gar", "Hel", "Ir", "Kal",
        "Lor", "Mal", "Mar", "Nor", "Or", "Sar", "Sel", "Tal", "Val", "Vel",
    ];
    const END: [&str; 24] = [
        "and", "ara", "ath", "avo", "den", "dor", "eia", "ena", "esh", "eth", "gard", "helm", "ia",
        "in", "is", "mere", "nor", "on", "ost", "ova", "ran", "um", "un", "vale",
    ];
    let hash = blake3::hash(&id.to_le_bytes());
    let bytes = hash.as_bytes();
    format!(
        "{}{}",
        START[usize::from(bytes[0]) % START.len()],
        END[usize::from(bytes[1]) % END.len()]
    )
}
