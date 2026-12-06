pub mod character;
pub mod growth;
pub mod physics;
pub mod typing;

pub use character::{BearKind, DisplayMode, DuoSceneKind, Facing, PetAction, SnackKind};
pub use growth::{
    BondLevel, BondUnlock, GrowthProfile, PersonalityKind, PersonalityWeights, VitalStats,
    ambient_line,
};
pub use physics::{PetConfig, PetSimulation, StepOutcome, WorkArea};
pub use typing::{
    KEYBOARD_ROWS, KeyId, KeySpec, KeyZone, TypingMode, TypingSnapshot, TypingTier, TypingTracker,
};
