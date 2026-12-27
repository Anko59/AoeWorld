use super::*;

mod validation;
pub(super) use validation::validate;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    Hello {
        version: u16,
        resume_token: Option<ResumeToken>,
    },
    Subscribe {
        revision: u64,
        region: TileRect,
        /// The client draws single units here (sprite level of detail), not
        /// markers or the map: the server's level of detail follows it (#978).
        unit_zoom: bool,
    },
    MoveOrder {
        sequence: u64,
        entity_id: EntityId,
        destination: WorldPosition,
        /// Fight enemies met on the way, like a group attack-move.
        attack_move: bool,
    },
    Resync {
        revision: u64,
    },
    GatherOrder {
        sequence: u64,
        entity_id: EntityId,
        resource_id: u64,
    },
    TrainOrder {
        sequence: u64,
        building_id: EntityId,
        kind: UnitKind,
    },
    /// Cancel one specific prepaid entry and refund its cost.
    CancelProductionOrder {
        sequence: u64,
        building_id: EntityId,
        entry_id: u64,
    },
    /// Attack another player's unit or building: walk into melee range, then
    /// hit until the target dies. Cancelled by a later move or gather order.
    AttackOrder {
        sequence: u64,
        entity_id: EntityId,
        target_id: EntityId,
    },
    /// Place a foundation of `kind` with its top-left tile at `origin` and send
    /// the named villagers to build it, or use an empty group for shared land construction.
    /// The cost is paid on acceptance. Use
    /// `BuildWallOrder` for wall or road lines.
    BuildOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        builder_ids: Vec<EntityId>,
        kind: BuildingKind,
        origin: TileCoord,
        queued: bool,
    },
    /// Lay wall or road segments (`kind` is a palisade wall, stone wall or road) from
    /// `from` to `to`, both included. A wall skips the tiles where no segment
    /// fits and does not pay for them; a road is laid whole or refused.
    BuildWallOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        builder_ids: Vec<EntityId>,
        kind: BuildingKind,
        from: TileCoord,
        to: TileCoord,
        queued: bool,
    },
    /// Cancel a foundation; the cost is refunded for the work not yet done.
    CancelConstructionOrder {
        sequence: u64,
        building_id: EntityId,
    },
    /// Send a villager to work a completed farm (one farmer per farm).
    FarmOrder {
        sequence: u64,
        entity_id: EntityId,
        farm_id: EntityId,
    },
    /// Send villagers to finish an unfinished foundation the player owns;
    /// nothing is charged.
    /// Resume construction or repair a damaged own building.
    ConstructOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        builder_ids: Vec<EntityId>,
        building_id: EntityId,
    },
    /// Research `tech` at a completed building; the cost is paid on acceptance.
    ResearchOrder {
        sequence: u64,
        building_id: EntityId,
        tech: Tech,
    },
    /// Refund up to five waiting units matching the clicked entry's kind.
    CancelProductionBatchOrder {
        sequence: u64,
        building_id: EntityId,
        entry_id: u64,
    },
    HuntOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        unit_ids: Vec<EntityId>,
        animal_id: EntityId,
    },
    /// Halt owned units and sheep at their authoritative positions.
    StopOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        unit_ids: Vec<EntityId>,
    },
    /// Buy 100 units of a commodity for gold at a completed, owned Market;
    /// the cost is the current price plus DE's 30% commission.
    MarketBuy {
        sequence: u64,
        building_id: EntityId,
        resource: TradeResource,
    },
    /// Sell 100 units of a commodity for gold at a completed, owned Market;
    /// the payout is the current price minus DE's 30% commission.
    MarketSell {
        sequence: u64,
        building_id: EntityId,
        resource: TradeResource,
    },
    /// Appended variant: authenticate for exactly one match slot with the
    /// token issued at match creation. Unlike `Hello`, an unknown token is an
    /// error, never a lobby join, so an AI process can
    /// never take a human's slot.
    JoinSlot {
        version: u16,
        token: ResumeToken,
    },
    SetRallyOrder {
        sequence: u64,
        building_id: EntityId,
        target: RallyTarget,
    },
    /// Append a movement destination instead of replacing the current order.
    QueueMoveOrder {
        sequence: u64,
        entity_id: EntityId,
        destination: WorldPosition,
        /// The leg fights along its own route, like an attack-move formation.
        attack_move: bool,
    },
    /// Prepay or cancel one farm reseed at a Mill.
    FarmReseedOrder {
        sequence: u64,
        building_id: EntityId,
        add: bool,
    },
    /// Toggle automatic exploration for the selected eligible units.
    AutoScoutOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        unit_ids: Vec<EntityId>,
        enabled: bool,
    },
    BuildBridgeOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        builder_ids: Vec<EntityId>,
        from: TileCoord,
        to: TileCoord,
        queued: bool,
    },
    GarrisonOrder {
        sequence: u64,
        entity_id: EntityId,
        building_id: EntityId,
    },
    UngarrisonOrder {
        sequence: u64,
        building_id: EntityId,
        entity_id: Option<EntityId>,
    },
    LoadOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        unit_ids: Vec<EntityId>,
        transport_id: EntityId,
    },
    UnloadOrder {
        sequence: u64,
        transport_id: EntityId,
        destination: TileCoord,
    },
    /// One military group route. No destination changes posture in place.
    FormationOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        unit_ids: Vec<EntityId>,
        formation: aoe_core::Formation,
        destination: Option<WorldPosition>,
        queued: bool,
        attack_move: bool,
    },
    StanceOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        unit_ids: Vec<EntityId>,
        stance: CombatStance,
    },
    /// Delete owned units and buildings: a unit dies, a complete building is
    /// destroyed (occupants are ejected) and a foundation is cancelled with its
    /// refund. Any foreign, unknown or repeated id refuses the whole order.
    DeleteOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
    },
    /// A command addressed to the General himself, not to his army.
    GeneralOrder {
        sequence: u64,
        entity_id: EntityId,
        command: GeneralCommand,
    },
    /// Set one owned Steward's resource-mix weights (food, wood, gold, stone),
    /// villager cap and training switch. Refused values change nothing.
    StewardSettingsOrder {
        sequence: u64,
        steward_id: EntityId,
        weights: [u8; 4],
        cap: u8,
        training: bool,
    },
    StewardDismissOrder {
        sequence: u64,
        steward_id: EntityId,
    },
    VassalSettingsOrder {
        sequence: u64,
        vassal_id: EntityId,
        /// Fortification strength, road density and building speed percentages.
        settings: [u8; 3],
    },
    /// Buy or sell up to `lots` consecutive lots of 100 units at a completed,
    /// owned Market. It is exactly `lots` single trades in a row: each lot is
    /// priced at the price the previous lot left, and the order stops (keeping
    /// what it did) at the first lot the stockpile cannot pay for.
    MarketTradeOrder {
        sequence: u64,
        building_id: EntityId,
        resource: TradeResource,
        buy: bool,
        lots: u32,
    },
    /// Send a Trade Cart (or Cog) to shuttle between the named own, completed
    /// Market (or Dock) and the farthest one of an ally, never another own one;
    /// manual orders end the run.
    TradeOrder {
        sequence: u64,
        entity_id: EntityId,
        building_id: EntityId,
    },
    BackToWorkOrder {
        sequence: u64,
        building_id: EntityId,
    },
    TownBellOrder {
        sequence: u64,
        building_id: EntityId,
    },
    PatrolOrder {
        sequence: u64,
        entity_id: EntityId,
        destination: WorldPosition,
    },
    /// A mixed selection moves together where formation rules permit it.
    MoveSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        unit_ids: Vec<EntityId>,
        formation: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
    },
    AttackSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
        target_id: EntityId,
    },
    /// One production click. Building IDs can repeat to queue several units.
    TrainBatchOrder {
        sequence: u64,
        kind: UnitKind,
        #[serde(deserialize_with = "bounded_training_batch")]
        building_ids: Vec<EntityId>,
    },
    /// One click for a whole selection: every unit gathers the same resource.
    GatherSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
        resource_id: u64,
    },
    PatrolSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
        destination: WorldPosition,
    },
    GarrisonSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
        building_id: EntityId,
    },
    /// Generals walk alone; each leaves its army where it stands.
    GeneralMoveAloneSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
        destination: WorldPosition,
    },
    RelicOrder {
        sequence: u64,
        action: RelicAction,
    },
    DiplomacyOrder {
        sequence: u64,
        player: PlayerId,
        stance: DiplomaticStance,
    },
    TributeOrder {
        sequence: u64,
        player: PlayerId,
        market: EntityId,
        resource: ResourceKind,
        amount: u32,
    },
    DiplomacyMessageOrder {
        sequence: u64,
        player: PlayerId,
        message: DiplomacyMessage,
    },
    AlliedFlareOrder {
        sequence: u64,
        tile: TileCoord,
    },
    MatchChatOrder {
        sequence: u64,
        audience: MatchChatAudience,
        body: MatchChatBody,
    },
    AlliedVictoryOrder {
        sequence: u64,
        enabled: bool,
    },
    /// A command to a seated Governor: it replaces the Governor's intent and is held by the King.
    GovernorOrder {
        sequence: u64,
        governor_id: EntityId,
        command: GovernorCommand,
    },
    /// A command to an Abbot: it replaces the Abbot's intent and is held by the King.
    AbbotOrder {
        sequence: u64,
        abbot_id: EntityId,
        command: AbbotCommand,
    },
    /// A command to a Ranger: it replaces the Ranger's intent and is held by the King.
    RangerOrder {
        sequence: u64,
        ranger_id: EntityId,
        command: RangerCommand,
    },
    /// `TradeOrder` toward the allied Market (or Dock) standing at `tile`,
    /// known by position only: the trader runs between it and its nearest own one.
    AlliedTradeOrder {
        sequence: u64,
        entity_id: EntityId,
        tile: TileCoord,
    },
    /// Shows this connection alone the whole live world, or its player's own
    /// view again. The next `Subscribe` is answered with the new view.
    SeeEverything {
        on: bool,
    },
    /// First message of a spectator: it holds no seat and gives no orders. It
    /// starts with the whole live world.
    Spectate {
        version: u16,
    },
    /// Whose view, scores and stock a spectator is shown from now on. The next
    /// `Subscribe` is answered with it.
    Watch {
        player: PlayerId,
    },
    /// Keeps `camp` as the player's war camp number `index`, one past the last
    /// for a new one. None takes that camp away.
    CampOrder {
        sequence: u64,
        index: u8,
        camp: Option<aoe_core::Camp>,
    },
    /// Build a gate from `origin` along y when `vertical`, else along x.
    BuildGateOrder {
        sequence: u64,
        #[serde(deserialize_with = "economy::bounded_builders")]
        builder_ids: Vec<EntityId>,
        kind: BuildingKind,
        origin: TileCoord,
        vertical: bool,
        queued: bool,
    },
    /// Raises an army at `place`: the men are trained at the producers nearest
    /// to it and gather there, until all are trained or the order is cancelled.
    RaiseArmyOrder {
        sequence: u64,
        place: WorldPosition,
        mix: aoe_core::ArmyMix,
    },
    /// Ends one of the player's army orders; its men in the queues are paid back.
    CancelArmyOrder {
        sequence: u64,
        order: u32,
    },
    /// Villagers bring their loads to one drop-off building; those whose load it does not take
    /// walk beside it.
    DropOffSelectionOrder {
        sequence: u64,
        #[serde(deserialize_with = "bounded_members")]
        entity_ids: Vec<EntityId>,
        building_id: EntityId,
    },
    DealOrder {
        sequence: u64,
        player: PlayerId,
        action: DealAction,
    },
}

pub const MAX_TRAIN_BATCH: usize = 5;

fn bounded_training_batch<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<EntityId>, D::Error> {
    economy::bounded::<D, _, MAX_TRAIN_BATCH>(d)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RangerCommand {
    /// Walk the crew around a place to find what is there.
    Sweep { at: TileCoord },
    /// Stand the crew on posts around a place.
    Watch { at: TileCoord },
    /// Give the Ranger back to its own judgement.
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbbotCommand {
    /// Follow a General so the crew heals its army.
    AttachGeneral { general: EntityId },
    /// Stand in the town at a place and fetch relics for its Monastery.
    AttachTown { at: TileCoord },
    /// Fetch relics around where the Abbot stands now.
    CollectRelics,
    /// Give the Abbot back to its own judgement.
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GovernorCommand {
    /// Resource mix (food, wood, gold, stone) for the province's Stewards.
    Focus { weights: [u8; 4] },
    /// Found a Town Center near a place.
    FoundTown { near: TileCoord },
    /// Train a Steward at the Town Center at a place.
    TrainSteward { at: TileCoord },
    /// Give the office back to its own judgement.
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GeneralCommand {
    /// Walk alone; the army holds its place and is not led.
    MoveAlone { destination: WorldPosition },
    /// The Train button: buy recruits toward the army limit, or stop.
    SetTraining { enabled: bool },
    /// Unit-mix sliders, 0..=100 per role (infantry, archers, cavalry, siege, scouts).
    SetMix { mix: [u8; 5] },
}

fn bounded_members<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<EntityId>, D::Error> {
    economy::bounded::<D, _, { aoe_core::MAX_FORMATION_MEMBERS }>(d)
}
