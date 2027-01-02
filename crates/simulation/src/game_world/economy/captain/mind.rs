//! The one interface between a Captain and the game, so that different minds can lead armies.
//! A mind gets a copy of what its company sees and its realm owns, never the world, and answers
//! with orders. The game checks every order against the roster and the player's own orders.
use super::{CaptainState, CompanyKind};
use crate::{BuildingKind, GameWorld, Stockpile, UnitKind};
use aoe_core::{CombatStance, EntityId, Formation, PlayerId, WorldPosition};
use std::sync::Arc;

/// One realm's Captains. It must be pure: the same view gives the same answer, at every worker
/// count, so it keeps nothing between two calls. Its orders are not saved: a loaded game asks
/// it again. On the player's march it has a limited number of turns for anything else.
pub trait CaptainMind: std::fmt::Debug + Send + Sync {
    /// Orders for one Captain's army, asked once a second.
    fn command(&self, view: &CaptainView) -> CaptainPlan;
    /// The units to try at one idle production building, best first. The first that the game
    /// accepts is bought.
    fn recruit(&self, view: &RecruitView) -> Vec<UnitKind>;
    /// Whether the mind looks for enemies while it carries out the player's march. Looking costs
    /// a survey; without it the view names no enemies there.
    fn watches_march(&self) -> bool {
        true
    }
}

/// The Captain or one of his soldiers, under his control right now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptainSoldier {
    pub id: EntityId,
    pub kind: UnitKind,
    pub position: WorldPosition,
    pub hp: u16,
    pub max_hp: u16,
    /// Walking, planning a way or fighting.
    pub busy: bool,
    pub fighting: bool,
}

/// A company with the soldiers the Captain can order. Men on the player's orders, at sea or
/// building are left out.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CaptainCompany {
    /// The sergeant, whose ID names the company in an order.
    pub leader: EntityId,
    pub kind: CompanyKind,
    /// How it lines up when it is next sent somewhere, or stands free.
    pub formation: Formation,
    /// `None` while its soldiers have different ones.
    pub stance: Option<CombatStance>,
    pub soldiers: Vec<CaptainSoldier>,
}

/// An enemy unit the company sees now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptainSighting {
    pub id: EntityId,
    pub player: PlayerId,
    pub kind: UnitKind,
    pub position: WorldPosition,
    pub hp: u16,
    pub max_hp: u16,
}

/// An enemy building near the Captain that his realm sees now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptainSite {
    pub id: EntityId,
    pub player: PlayerId,
    pub kind: BuildingKind,
    pub position: WorldPosition,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CaptainView {
    pub tick: u64,
    pub civilisation: Option<u16>,
    pub captain: CaptainSoldier,
    pub companies: Vec<CaptainCompany>,
    /// Where the army was sent.
    pub destination: Option<WorldPosition>,
    /// Set while the player's march is carried out: the point to go to now, which is the near
    /// bank when water lies in the way.
    pub leg: Option<WorldPosition>,
    /// Where the army last marched together.
    pub last_march: Option<WorldPosition>,
    /// What the last plan called the army's state.
    pub state: CaptainState,
    pub enemies: Vec<CaptainSighting>,
    pub enemy_buildings: Vec<CaptainSite>,
}

impl CaptainView {
    pub fn soldiers(&self) -> impl Iterator<Item = &CaptainSoldier> {
        self.companies.iter().flat_map(|c| &c.soldiers)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum CaptainActor {
    Captain,
    /// A company, named by its sergeant. There are no orders to single soldiers.
    Company(EntityId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptainOrder {
    pub who: CaptainActor,
    pub to: WorldPosition,
    pub attack_move: bool,
}

/// The army attack-moves as one formation and the Captain walks behind it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArmyMarch {
    pub to: WorldPosition,
    /// Whether the Engineer goes along.
    pub engineer: bool,
}

/// How a company, named by its sergeant, lines up and fights; `None` leaves it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompanyPosture {
    pub company: EntityId,
    /// Nobody leaves a fight for it: the company takes it up afterwards. Companies that march
    /// together do so in a line unless all of them have the same one.
    pub formation: Option<Formation>,
    /// A soldier keeps the stance the player gave him.
    pub stance: Option<CombatStance>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CaptainPlan {
    /// Shown to the player and handed back in the next view; `None` leaves it.
    pub state: Option<CaptainState>,
    /// Companies and a Captain named in `orders` do not take part.
    pub march: Option<ArmyMarch>,
    /// Companies to divide in two, named by sergeant.
    pub split: Vec<EntityId>,
    /// The first to each company counts. One that changes nothing costs nothing.
    pub postures: Vec<CompanyPosture>,
    /// The first order to each actor counts.
    pub orders: Vec<CaptainOrder>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecruitView {
    pub civilisation: Option<u16>,
    pub building: BuildingKind,
    /// What the building trains now that the army's mix asks for, in card order, with its place
    /// in `mix` and `counts`.
    pub units: Vec<(UnitKind, usize)>,
    /// The army lacks its Engineer and this building trains him.
    pub engineer: bool,
    /// Soldiers present and paid for, by share of the mix.
    pub counts: [usize; 5],
    /// The player's sliders.
    pub mix: [u8; 5],
    /// The ram of the realm's workshop line.
    pub ram: UnitKind,
    pub stockpile: Stockpile,
}

pub(super) type Mind = Option<Arc<dyn CaptainMind>>;

impl GameWorld {
    /// Give `player`'s Captains another mind. It belongs to the running match, like a computer
    /// player: it is not saved, so set it again after loading.
    pub fn set_captain_mind(&mut self, player: PlayerId, mind: Arc<dyn CaptainMind>) {
        self.economy.captains.minds.insert(player, mind);
    }

    pub(super) fn captain_mind(&self, player: PlayerId) -> Mind {
        self.economy.captains.minds.get(&player).cloned()
    }
}

pub(super) fn command(mind: &Mind, view: &CaptainView) -> CaptainPlan {
    match mind {
        Some(mind) => mind.command(view),
        None => super::today::TodaysCaptain.command(view),
    }
}

pub(super) fn recruit(mind: &Mind, view: &RecruitView) -> Vec<UnitKind> {
    match mind {
        Some(mind) => mind.recruit(view),
        None => super::today::TodaysCaptain.recruit(view),
    }
}
