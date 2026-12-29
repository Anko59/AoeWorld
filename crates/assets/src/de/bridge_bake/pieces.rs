//! Which straight piece a source file draws, and where its timber posts are.
use super::CELLS;
use crate::dat;

const BRIDGES: std::ops::RangeInclusive<i32> = 605..=610;
const SOURCE: &str = "de/s_bridge_";

/// A post in the straight timber art, relative to the anchor, and its edge:
/// -1 far, 1 near.
pub(super) type Post = ([i32; 4], f64);
/// Posts of the top, middle and bottom piece of the two axes.
const POST_BOXES: [[&[Post]; 3]; 2] = [
    [
        &[
            ([4, -46, 17, -27], -1.0),
            ([-37, -33, -26, 11], -1.0),
            ([35, -29, 47, -6], 1.0),
            ([-2, -7, 8, 28], 1.0),
        ],
        &[([-32, -35, -18, -11], -1.0), ([13, -17, 23, 21], 1.0)],
        &[
            ([-21, -41, -10, -16], -1.0),
            ([-63, -20, -50, 3], -1.0),
            ([18, -18, 29, 14], 1.0),
            ([-23, 1, -13, 22], 1.0),
        ],
    ],
    [
        &[
            ([-16, -46, -2, -31], -1.0),
            ([-47, -29, -35, -6], 1.0),
            ([27, -33, 39, 11], -1.0),
            ([-7, -7, 4, 28], 1.0),
        ],
        &[([19, -35, 33, -12], -1.0), ([-23, -17, -12, 21], 1.0)],
        &[
            ([11, -41, 23, -15], -1.0),
            ([-28, -18, -17, 14], 1.0),
            ([50, -20, 65, 2], -1.0),
            ([13, 1, 24, 22], 1.0),
        ],
    ],
];

/// Which straight piece a source file draws.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::de) struct Piece {
    pub wooden: bool,
    pub along_x: bool,
    /// 0 top, 1 middle, 2 bottom.
    pub end: usize,
}

impl Piece {
    /// `s_bridge_[wood_]{a|b}_{top|middle|bottom}_x1`
    pub fn parse(stem: &str) -> Option<Self> {
        let name = stem.strip_prefix("s_bridge_")?.strip_suffix("_x1")?;
        let (wooden, name) = match name.strip_prefix("wood_") {
            Some(rest) => (true, rest),
            None => (false, name),
        };
        let (axis, end) = name.split_once('_')?;
        Some(Self {
            wooden,
            along_x: match axis {
                "a" => false,
                "b" => true,
                _ => return None,
            },
            end: ["top", "middle", "bottom"].iter().position(|e| *e == end)?,
        })
    }

    /// The middle piece of the same bridge, which lends its posts.
    pub fn middle_stem(self) -> String {
        format!(
            "s_bridge_{}{}_middle_x1",
            if self.wooden { "wood_" } else { "" },
            if self.along_x { "b" } else { "a" },
        )
    }

    pub fn posts(self, end: usize) -> &'static [Post] {
        POST_BOXES[usize::from(self.along_x)][end]
    }
}

/// Every straight piece of a bridge recipe gets one cell per slope. A piece
/// without its middle art is not baked, so it keeps its one cell.
pub(in crate::de) fn mark(recipes: &mut [dat::BuildingComposition], has: impl Fn(&str) -> bool) {
    for recipe in recipes.iter_mut().filter(|r| BRIDGES.contains(&r.unit_id)) {
        let states = recipe.states.iter_mut().filter(|s| s.role == 5);
        for part in recipe
            .parts
            .iter_mut()
            .chain(states.flat_map(|s| &mut s.parts))
        {
            let stem = part
                .source
                .strip_prefix("de/")
                .and_then(|s| s.strip_suffix(".sld"));
            if part.available
                && part.source.starts_with(SOURCE)
                && stem
                    .and_then(Piece::parse)
                    .is_some_and(|piece| has(&piece.middle_stem()))
            {
                part.angles = CELLS as u16;
            }
        }
    }
}
