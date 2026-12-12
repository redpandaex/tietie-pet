use serde::{Deserialize, Serialize};
use tietie_core::{DisplayMode, GrowthProfile, KeyboardFacing, TypingMode};

/// 用户桌面体验偏好。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PetPreferences {
    pub display_mode: DisplayMode,
    pub patrol_enabled: bool,
    pub click_through: bool,
    pub muted: bool,
    /// 宠物缩放倍率（0.75 ~ 1.50，默认 1.0）。
    pub scale: f32,
    /// 定时喝水轻提醒间隔（分钟；0 表示关闭，默认 45）。
    #[serde(default = "default_water_reminder_mins")]
    pub water_reminder_mins: u32,
    /// 番茄钟默认专注时长（分钟，默认 25）。
    #[serde(default = "default_pomodoro_mins")]
    pub pomodoro_mins: u32,
    /// 键盘同步打字模式（关闭 / 单熊独立键盘 / 双熊共用键盘）。
    #[serde(default)]
    pub typing_mode: TypingMode,
    /// 原存档没有朝向时，键盘默认面向正对屏幕的小熊。
    #[serde(default)]
    pub keyboard_facing: KeyboardFacing,
    /// 连续打字触发微汗的时长（秒；0 表示关闭流汗，默认 30）。
    #[serde(default = "default_typing_sweat_secs")]
    pub typing_sweat_secs: u32,
}

fn default_water_reminder_mins() -> u32 {
    45
}

fn default_pomodoro_mins() -> u32 {
    25
}

fn default_typing_sweat_secs() -> u32 {
    30
}

impl Default for PetPreferences {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::Dual,
            patrol_enabled: true,
            click_through: false,
            muted: false,
            scale: 1.0,
            water_reminder_mins: default_water_reminder_mins(),
            pomodoro_mins: default_pomodoro_mins(),
            typing_mode: TypingMode::Off,
            keyboard_facing: KeyboardFacing::default(),
            typing_sweat_secs: default_typing_sweat_secs(),
        }
    }
}

/// Phase 2 预留：贴贴成长日记条目结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiaryEntryStub {
    pub id: i64,
    pub date: String,
    pub author: String,
    pub content: String,
}

/// Phase 2 预留：长期记忆片段结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRecordStub {
    pub id: i64,
    pub category: String,
    pub summary: String,
    pub created_at: String,
}

/// 本地持久化存档。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveState {
    pub schema_version: u32,
    pub growth: GrowthProfile,
    pub preferences: PetPreferences,
    pub unlocked_props: Vec<String>,
}

impl Default for SaveState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            growth: GrowthProfile::default(),
            preferences: PetPreferences::default(),
            unlocked_props: vec!["milk_tea".to_string()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_saves_use_bear_facing_and_remember_a_later_switch() {
        let mut json = serde_json::to_value(SaveState::default()).unwrap();
        json["preferences"]
            .as_object_mut()
            .unwrap()
            .remove("keyboard_facing");
        let mut state: SaveState = serde_json::from_value(json).unwrap();
        assert_eq!(state.preferences.keyboard_facing, KeyboardFacing::Bear);
        state.preferences.keyboard_facing = KeyboardFacing::Viewer;
        let saved = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<SaveState>(&saved).unwrap(), state);
    }
}
