"""Enum types exported by the native module."""

class CombatStance:
    AGGRESSIVE: CombatStance
    DEFENSIVE: CombatStance
    STAND_GROUND: CombatStance
    NO_ATTACK: CombatStance
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class Formation:
    LINE: Formation
    BOX: Formation
    STAGGERED: Formation
    FLANK: Formation
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class GeneralState:
    IDLE: GeneralState
    MARCHING: GeneralState
    FIGHTING: GeneralState
    RETREATING: GeneralState
class ResourceKind:
    FOOD: ResourceKind
    WOOD: ResourceKind
    GOLD: ResourceKind
    STONE: ResourceKind
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class TradeResource:
    WOOD: TradeResource
    FOOD: TradeResource
    STONE: TradeResource
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class Age:
    DARK: Age
    FEUDAL: Age
    CASTLE: Age
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class UnitTask:
    IDLE: UnitTask
    MOVING: UnitTask
    GATHERING: UnitTask
    CARRYING: UnitTask
    RETURNING: UnitTask
    ATTACKING: UnitTask
    DYING: UnitTask
    BUILDING: UnitTask
    FARMING: UnitTask
    HUNTING: UnitTask
    SHEPHERDING: UnitTask
    FISHING: UnitTask
    SEEDING: UnitTask
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class AnimalKind:
    SHEEP: AnimalKind
    DEER: AnimalKind
    BOAR: AnimalKind
    WOLF: AnimalKind
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class AnimalTask:
    IDLE: AnimalTask
    FLEEING: AnimalTask
    ATTACKING: AnimalTask
    DEAD: AnimalTask
    CARCASS: AnimalTask
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class Visibility:
    UNEXPLORED: Visibility
    EXPLORED: Visibility
    VISIBLE: Visibility
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
class CommandResult:
    ACCEPTED: CommandResult
    REJECTED_DISCONNECTED: CommandResult
    REJECTED_UNKNOWN_ENTITY: CommandResult
    REJECTED_SEQUENCE: CommandResult
    REJECTED_RATE_LIMITED: CommandResult
    REJECTED_QUEUE_FULL: CommandResult
    REJECTED_INVALID_DESTINATION: CommandResult
    REJECTED_UNREACHABLE: CommandResult
    REJECTED_PATH_BUDGET_EXCEEDED: CommandResult
    REJECTED_NOT_OWNER: CommandResult
    REJECTED_WRONG_UNIT_KIND: CommandResult
    REJECTED_INVALID_RESOURCE: CommandResult
    REJECTED_INSUFFICIENT_FOOD: CommandResult
    REJECTED_POPULATION_CAP: CommandResult
    REJECTED_TRAINING_QUEUE_FULL: CommandResult
    REJECTED_RESOURCE_UNAVAILABLE: CommandResult
    REJECTED_INVALID_TARGET: CommandResult
    REJECTED_INSUFFICIENT_RESOURCES: CommandResult
    REJECTED_NOT_BUILDABLE: CommandResult
    REJECTED_REQUIREMENT_MISSING: CommandResult
    REJECTED_INVALID_PLACEMENT: CommandResult
    REJECTED_UNDER_CONSTRUCTION: CommandResult
    REJECTED_ALREADY_COMPLETE: CommandResult
    REJECTED_FARM_UNAVAILABLE: CommandResult
    REJECTED_NOT_RESEARCHABLE: CommandResult
    REJECTED_ALREADY_RESEARCHED: CommandResult
    REJECTED_RESEARCH_BUSY: CommandResult
    REJECTED_TECH_REQUIREMENT: CommandResult
    REJECTED_REQUIRES_FEUDAL_AGE: CommandResult
    REJECTED_NO_MARKET: CommandResult
    REJECTED_WORLD_LIMIT: CommandResult
    REJECTED_ORDER_TOO_LARGE: CommandResult
    REJECTED_GARRISON_FULL: CommandResult
    REJECTED_STEWARD_EXISTS: CommandResult
    REJECTED_STEWARD_LEASH: CommandResult
    REJECTED_STEWARD_HOME: CommandResult
    REJECTED_INVALID_STEWARD_SETTINGS: CommandResult
    REJECTED_GOVERNOR_EXISTS: CommandResult
    REJECTED_COUNCILLOR_EXISTS: CommandResult
    REJECTED_UNEXPLORED_PLACEMENT: CommandResult
    REJECTED_REQUIRES_CASTLE_AGE: CommandResult
    REJECTED_REQUIRES_IMPERIAL_AGE: CommandResult
    def __int__(self) -> int: ...
    def __hash__(self) -> int: ...
