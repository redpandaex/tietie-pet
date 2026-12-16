pub mod character;
pub mod env;
pub mod growth;
pub mod physics;
pub mod play;
pub mod typing;

pub use character::{BearKind, DisplayMode, DuoSceneKind, Facing, PackId, PetAction, SnackKind};
pub use env::{AppCategory, BeatAnalyzer, DesktopEnvSnapshot, MusicBeatSnapshot, OverheatTracker};
pub use growth::{
    BondLevel, BondUnlock, GrowthProfile, PersonalityKind, PersonalityWeights, VitalStats,
    ambient_line, ambient_line_for_pack,
};
pub use physics::{PerchSurface, PetConfig, PetSimulation, StepOutcome, WorkArea};
pub use play::{BreakClock, BreakPose, BreakScene};
pub use typing::{
    KEYBOARD_ROWS, KeyId, KeyRipple, KeySpec, KeyZone, KeyboardFacing, PawPose, TypingMode, TypingSnapshot,
    TypingTier, TypingTracker, key_layout_pos,
};
