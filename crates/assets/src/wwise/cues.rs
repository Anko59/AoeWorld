//! What the browser asks for by name, and the installed sound it borrows.

pub(super) enum Source {
    /// A named event of the game.
    Event(&'static str),
    /// What a DE unit does while it works.
    Work(usize),
}
use Source::{Event, Work};

/// DE villagers by job.
const LUMBERJACK: usize = 123;
const MINER: usize = 124;
const BUILDER: usize = 118;

/// `web/interface/sound/events.js` tries the longest matching name first.
pub(super) const NAMED: &[(&str, Source)] = &[
    ("click", Event("Play_Button_UI")),
    ("click-tab", Event("Play_Button_Paper")),
    ("click-formation", Event("Play_Button_Soft")),
    ("click-stance", Event("Play_Button_Soft")),
    ("click-build", Event("Play_Button_GFX")),
    ("click-research", Event("Play_Button_GFX")),
    ("click-research-spies", Event("Play_Spy_Infiltration")),
    ("click-train", Event("Play_Button_GFX")),
    ("click-market-buy", Event("Play_Market_Buy")),
    ("click-market-sell", Event("Play_Market_Sell")),
    ("click-ungarrison", Event("Play_Garrison_Units_Out")),
    ("click-diplomacy", Event("Play_Button_Paper")),
    ("click-alert-bell", Event("Play_Button_Paper")),
    // Our own roads and bridges borrow the picks, hammers and timber of the villagers.
    ("click-build-road", Work(MINER)),
    ("click-build-bridge", Work(BUILDER)),
    ("click-build-palisade-wall", Work(LUMBERJACK)),
    ("appoint", Event("Play_Government_Type_Change")),
    ("tribute", Event("Play_Tribute")),
    ("jingle", Event("Play_Civilization_Jingle")),
    ("victory", Event("Play_Victory")),
    ("defeat", Event("Play_Defeat")),
    ("player-out", Event("Play_Player_Eliminated")),
    ("collapse", Event("Play_Wonder_Destroyed")),
    ("alert", Event("Play_Notification")),
    ("urgent", Event("Play_Under_Attack")),
    ("alert-SeatCaptured", Event("Play_Capture_Everything")),
    ("alert-KingdomTaken", Event("Play_Capture_Everything")),
    ("alert-KingKilled", Event("Play_Player_Eliminated")),
    ("alert-ManagerAttacked", Event("Play_Under_Attack")),
    ("alert-ManagerKilled", Event("Play_Monk_Convert_Complete")),
    ("alert-TownLost", Event("Play_Town_Under_Attack")),
    ("alert-ProvinceUngoverned", Event("Play_Capture_Broken")),
    ("alert-OrderDone", Event("Play_Objective_Changed")),
    ("alert-OrderRefused", Event("Play_Error")),
    ("alert-TraderWaits", Event("Play_Market_Sell")),
];

/// Numbered chat taunts, spoken instead of read out.
pub(super) const TAUNTS: std::ops::RangeInclusive<usize> = 1..=105;
