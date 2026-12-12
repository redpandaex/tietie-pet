pub mod character;
pub mod growth;
pub mod physics;
pub mod play;
pub mod typing;

pub use character::{BearKind, DisplayMode, DuoSceneKind, Facing, PetAction, SnackKind};
pub use growth::{
    BondLevel, BondUnlock, GrowthProfile, PersonalityKind, PersonalityWeights, VitalStats,
    ambient_line,
};
pub use physics::{PerchSurface, PetConfig, PetSimulation, StepOutcome, WorkArea};
pub use play::{BreakClock, BreakPose, BreakScene};
pub use typing::{
    KEYBOARD_ROWS, KeyId, KeyRipple, KeySpec, KeyZone, KeyboardFacing, PawPose, TypingMode, TypingSnapshot,
    TypingTier, TypingTracker, key_layout_pos,
};
