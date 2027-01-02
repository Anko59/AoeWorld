//! The scenes as data (`scenes.json`): who stands where, what is ordered when, what counts.
use super::minds::{League, Who};
use aoe_core::{TileCoord, TileRect};
use aoe_simulation::{Age, BuildingKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Ground {
    /// Small cuts: room all the way, a gap on the way, a river between the ends.
    Open,
    Passage,
    River,
    /// Cuts twice as wide and high: room for towns, and a way with a gap in it.
    Land,
    Road,
    /// The largest cuts: a town at each end and several armies between them.
    Front,
}

/// A side with no mind of its own follows `Orders`; `Nobody` leaves the other end empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Opponent {
    Orders,
    Nobody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Place {
    Home,
    Far,
    Centre,
    Flank,
    Corner,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Goal {
    /// Stand there at the end, with no enemy near.
    #[default]
    Hold,
    /// Bring nine of ten men there, harming no neutral realm.
    Arrive,
    /// The enemy's Town Center is razed or occupied, and somebody lives to tell.
    Take,
    /// The own Town Center still stands and is still one's own.
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Men {
    Horse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Leader {
    Foot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub(super) enum SceneAge {
    #[serde(rename = "each")]
    Each,
    #[serde(untagged)]
    One(Age),
}

fn centre() -> Vec<(u64, Place)> {
    vec![(0, Place::Centre)]
}

fn home() -> Place {
    Place::Home
}

fn food() -> [u32; 4] {
    [1000, 0, 0, 0]
}

/// One realm in a scene.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Side {
    /// Soldiers for about this price in resources, drawn from the realm's own army. With a
    /// General, for each of his Captains.
    #[serde(default)]
    pub worth: u32,
    /// Captains under a General. None for an army with one Captain and no General.
    #[serde(default)]
    pub captains: usize,
    pub men: Option<Men>,
    pub leader: Option<Leader>,
    #[serde(default)]
    pub rams: usize,
    #[serde(default)]
    pub ships: usize,
    #[serde(default = "home")]
    pub at: Place,
    /// Where its army stands at the start, when that is not at home.
    pub army: Option<Place>,
    /// Second and destination of each order. The last one is the goal.
    #[serde(default = "centre")]
    pub orders: Vec<(u64, Place)>,
    #[serde(default)]
    pub goal: Goal,
    /// Second in which the Captain dies.
    pub falls: Option<u64>,
    /// The player sends one soldier elsewhere for a while.
    #[serde(default)]
    pub borrowed: bool,
    #[serde(default)]
    pub neutral: bool,
    #[serde(default)]
    pub train: bool,
    /// Food, wood, gold and stone.
    #[serde(default = "food")]
    pub stock: [u32; 4],
    #[serde(default)]
    pub buildings: Vec<BuildingKind>,
    #[serde(default)]
    pub walls: bool,
}

fn minute() -> u64 {
    60
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scene {
    pub kind: String,
    pub group: String,
    pub title: String,
    pub ground: Ground,
    #[serde(default = "minute")]
    pub seconds: u64,
    /// None when two minds meet.
    pub opponent: Option<Opponent>,
    pub age: Option<SceneAge>,
    /// Count its instructions as well.
    #[serde(default)]
    pub cost: bool,
    /// The one side given stands at both ends.
    #[serde(default)]
    both_sides: bool,
    pub sides: Vec<Side>,
    #[serde(skip)]
    pub league: League,
    /// The Captain who serves under every General.
    #[serde(skip)]
    pub captain: Who,
}

impl Scene {
    pub(super) fn duel(&self) -> bool {
        self.opponent.is_none()
    }
}

pub(super) fn all(league: League) -> Result<Vec<Scene>, serde_json::Error> {
    let mut scenes: Vec<Scene> = serde_json::from_str(match league {
        League::Captains => include_str!("../captains/scenes.json"),
        League::Generals => include_str!("../generals/scenes.json"),
    })?;
    for scene in &mut scenes {
        scene.league = league;
        if scene.both_sides {
            scene.sides.extend_from_within(..1);
        }
    }
    Ok(scenes)
}

/// Where the named places of a cut are.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub size: TileCoord,
}

impl Ground {
    pub(super) fn frame(self) -> Frame {
        let size = match self {
            Self::Open | Self::Passage | Self::River => TileCoord::new(48, 24),
            Self::Land | Self::Road => TileCoord::new(96, 48),
            Self::Front => TileCoord::new(160, 96),
        };
        Frame { size }
    }
}

impl Frame {
    pub(super) fn bounds(self) -> TileRect {
        TileRect::new(TileCoord::new(0, 0), self.size)
    }

    /// `end` is the end of the cut the realm starts from: 0 left, 1 right.
    pub(super) fn at(self, place: Place, end: usize) -> TileCoord {
        let (w, h) = (self.size.x, self.size.y);
        let ends = [
            TileCoord::new(w / 6, h / 2),
            TileCoord::new(w * 5 / 6, h / 2),
        ];
        match place {
            Place::Home => ends[end],
            Place::Far => ends[1 - end],
            Place::Centre => TileCoord::new(w / 2, h / 2),
            Place::Flank => TileCoord::new(w / 2, h / 6),
            Place::Corner => TileCoord::new([w / 4, w * 3 / 4][end], h / 8),
        }
    }
}
