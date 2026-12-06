//! 实时键盘同步打字引擎：
//! - 将 Windows 底层物理键码无痕映射为 60% ANSI 实体键帽（绝不记录、拼接或落盘文本内容）；
//! - 基于 3 秒滑动窗口计算实时手速（KPS），带迟滞防抖驱动四档表情演化：
//!   `Idle`（待机）→ `Normal`（正常节奏）→ `Fast`（高速认真）→ `Sweat`（狂飙爆汗）→ `Cooldown`（停手擦汗喘气）；
//! - 精确对齐单熊正面镜像视角与双熊并排视角的左右熊掌落点帧索引。

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// 键盘打字同步模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypingMode {
    /// 关闭键盘同步，恢复常规桌宠巡逻与互动。
    #[default]
    Off,
    /// 单熊独立模式：当前可见的每只熊各自配一把迷你 60% 实体键盘。
    Solo,
    /// 双熊共用模式：一二（左半区）与布布（右半区）并排共用一把宽版 60% 机械键盘。
    DuoShared,
}

impl TypingMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "关闭键盘",
            Self::Solo => "单熊键盘",
            Self::DuoShared => "双熊共用",
        }
    }

    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// 键盘水平分区（决定熊掌拍打左/右/偏内/偏外或双掌齐拍）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyZone {
    LeftOuter,
    LeftInner,
    RightInner,
    RightOuter,
    Both,
}

/// 打字手速等级状态机。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TypingTier {
    #[default]
    Idle,
    Normal,
    Fast,
    Sweat,
    Cooldown,
}

impl TypingTier {
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Idle => "待命中",
            Self::Normal => "打字中",
            Self::Fast => "专注输出",
            Self::Sweat => "狂飙爆汗",
            Self::Cooldown => "呼~缓口气",
        }
    }
}

/// 60% ANSI 实体机械键盘键帽枚举（61 键，每行总宽严格 15.0u）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyId {
    Esc,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Digit0,
    Minus,
    Equal,
    Backspace,
    Tab,
    Q,
    W,
    E,
    R,
    T,
    Y,
    U,
    I,
    O,
    P,
    LBracket,
    RBracket,
    Backslash,
    CapsLock,
    A,
    S,
    D,
    F,
    G,
    H,
    J,
    K,
    L,
    Semicolon,
    Quote,
    Enter,
    LShift,
    Z,
    X,
    C,
    V,
    B,
    N,
    M,
    Comma,
    Period,
    Slash,
    RShift,
    LCtrl,
    LWin,
    LAlt,
    Space,
    RAlt,
    Fn,
    RCtrl,
}

#[derive(Debug, Clone, Copy)]
pub struct KeySpec {
    pub id: KeyId,
    pub label: &'static str,
    pub width_units: f32,
    pub is_modifier: bool,
}

const fn k(id: KeyId, label: &'static str, width_units: f32, is_modifier: bool) -> KeySpec {
    KeySpec {
        id,
        label,
        width_units,
        is_modifier,
    }
}

pub const ROW_0: &[KeySpec] = &[
    k(KeyId::Esc, "Esc", 1.0, true),
    k(KeyId::Digit1, "1", 1.0, false),
    k(KeyId::Digit2, "2", 1.0, false),
    k(KeyId::Digit3, "3", 1.0, false),
    k(KeyId::Digit4, "4", 1.0, false),
    k(KeyId::Digit5, "5", 1.0, false),
    k(KeyId::Digit6, "6", 1.0, false),
    k(KeyId::Digit7, "7", 1.0, false),
    k(KeyId::Digit8, "8", 1.0, false),
    k(KeyId::Digit9, "9", 1.0, false),
    k(KeyId::Digit0, "0", 1.0, false),
    k(KeyId::Minus, "-", 1.0, false),
    k(KeyId::Equal, "=", 1.0, false),
    k(KeyId::Backspace, "⌫", 2.0, true),
];

pub const ROW_1: &[KeySpec] = &[
    k(KeyId::Tab, "Tab", 1.5, true),
    k(KeyId::Q, "Q", 1.0, false),
    k(KeyId::W, "W", 1.0, false),
    k(KeyId::E, "E", 1.0, false),
    k(KeyId::R, "R", 1.0, false),
    k(KeyId::T, "T", 1.0, false),
    k(KeyId::Y, "Y", 1.0, false),
    k(KeyId::U, "U", 1.0, false),
    k(KeyId::I, "I", 1.0, false),
    k(KeyId::O, "O", 1.0, false),
    k(KeyId::P, "P", 1.0, false),
    k(KeyId::LBracket, "[", 1.0, false),
    k(KeyId::RBracket, "]", 1.0, false),
    k(KeyId::Backslash, "\\", 1.5, true),
];

pub const ROW_2: &[KeySpec] = &[
    k(KeyId::CapsLock, "Caps", 1.75, true),
    k(KeyId::A, "A", 1.0, false),
    k(KeyId::S, "S", 1.0, false),
    k(KeyId::D, "D", 1.0, false),
    k(KeyId::F, "F", 1.0, false),
    k(KeyId::G, "G", 1.0, false),
    k(KeyId::H, "H", 1.0, false),
    k(KeyId::J, "J", 1.0, false),
    k(KeyId::K, "K", 1.0, false),
    k(KeyId::L, "L", 1.0, false),
    k(KeyId::Semicolon, ";", 1.0, false),
    k(KeyId::Quote, "'", 1.0, false),
    k(KeyId::Enter, "↵", 2.25, true),
];

pub const ROW_3: &[KeySpec] = &[
    k(KeyId::LShift, "Shift", 2.25, true),
    k(KeyId::Z, "Z", 1.0, false),
    k(KeyId::X, "X", 1.0, false),
    k(KeyId::C, "C", 1.0, false),
    k(KeyId::V, "V", 1.0, false),
    k(KeyId::B, "B", 1.0, false),
    k(KeyId::N, "N", 1.0, false),
    k(KeyId::M, "M", 1.0, false),
    k(KeyId::Comma, ",", 1.0, false),
    k(KeyId::Period, ".", 1.0, false),
    k(KeyId::Slash, "/", 1.0, false),
    k(KeyId::RShift, "Shift", 2.75, true),
];

pub const ROW_4: &[KeySpec] = &[
    k(KeyId::LCtrl, "Ctrl", 1.25, true),
    k(KeyId::LWin, "Win", 1.25, true),
    k(KeyId::LAlt, "Alt", 1.25, true),
    k(KeyId::Space, "Space", 6.25, false),
    k(KeyId::RAlt, "Alt", 1.25, true),
    k(KeyId::Fn, "Fn", 1.25, true),
    k(KeyId::RCtrl, "Ctrl", 2.5, true),
];

pub const KEYBOARD_ROWS: [&[KeySpec]; 5] = [ROW_0, ROW_1, ROW_2, ROW_3, ROW_4];

impl KeyId {
    pub const fn zone(self) -> KeyZone {
        match self {
            Self::Space => KeyZone::Both,
            Self::Esc
            | Self::Digit1
            | Self::Digit2
            | Self::Digit3
            | Self::Tab
            | Self::Q
            | Self::W
            | Self::E
            | Self::CapsLock
            | Self::A
            | Self::S
            | Self::D
            | Self::LShift
            | Self::Z
            | Self::X
            | Self::C
            | Self::LCtrl
            | Self::LWin
            | Self::LAlt => KeyZone::LeftOuter,
            Self::Digit4
            | Self::Digit5
            | Self::Digit6
            | Self::R
            | Self::T
            | Self::F
            | Self::G
            | Self::V
            | Self::B => KeyZone::LeftInner,
            Self::Digit7
            | Self::Digit8
            | Self::Y
            | Self::U
            | Self::H
            | Self::J
            | Self::N
            | Self::M => KeyZone::RightInner,
            Self::Digit9
            | Self::Digit0
            | Self::Minus
            | Self::Equal
            | Self::Backspace
            | Self::I
            | Self::O
            | Self::P
            | Self::LBracket
            | Self::RBracket
            | Self::Backslash
            | Self::K
            | Self::L
            | Self::Semicolon
            | Self::Quote
            | Self::Enter
            | Self::Comma
            | Self::Period
            | Self::Slash
            | Self::RShift
            | Self::RAlt
            | Self::Fn
            | Self::RCtrl => KeyZone::RightOuter,
        }
    }

    pub const fn is_left_side(self) -> bool {
        matches!(self.zone(), KeyZone::LeftOuter | KeyZone::LeftInner)
    }

    pub const fn is_right_side(self) -> bool {
        matches!(self.zone(), KeyZone::RightInner | KeyZone::RightOuter)
    }

    /// 将 Windows Raw Input 的 `(VKey, MakeCode, is_e0)` 映射为 60% 实体键位。
    pub const fn from_win32_raw(vkey: u16, make_code: u16, is_e0: bool) -> Option<Self> {
        match vkey {
            0x08 => Some(Self::Backspace),
            0x09 => Some(Self::Tab),
            0x0D => Some(Self::Enter),
            0x10 => {
                if make_code == 0x36 {
                    Some(Self::RShift)
                } else {
                    Some(Self::LShift)
                }
            }
            0x11 => {
                if is_e0 {
                    Some(Self::RCtrl)
                } else {
                    Some(Self::LCtrl)
                }
            }
            0x12 => {
                if is_e0 {
                    Some(Self::RAlt)
                } else {
                    Some(Self::LAlt)
                }
            }
            0x14 => Some(Self::CapsLock),
            0x1B => Some(Self::Esc),
            0x20 => Some(Self::Space),
            0x30 | 0x60 => Some(Self::Digit0),
            0x31 | 0x61 => Some(Self::Digit1),
            0x32 | 0x62 => Some(Self::Digit2),
            0x33 | 0x63 => Some(Self::Digit3),
            0x34 | 0x64 => Some(Self::Digit4),
            0x35 | 0x65 => Some(Self::Digit5),
            0x36 | 0x66 => Some(Self::Digit6),
            0x37 | 0x67 => Some(Self::Digit7),
            0x38 | 0x68 => Some(Self::Digit8),
            0x39 | 0x69 => Some(Self::Digit9),
            0x41 => Some(Self::A),
            0x42 => Some(Self::B),
            0x43 => Some(Self::C),
            0x44 => Some(Self::D),
            0x45 => Some(Self::E),
            0x46 => Some(Self::F),
            0x47 => Some(Self::G),
            0x48 => Some(Self::H),
            0x49 => Some(Self::I),
            0x4A => Some(Self::J),
            0x4B => Some(Self::K),
            0x4C => Some(Self::L),
            0x4D => Some(Self::M),
            0x4E => Some(Self::N),
            0x4F => Some(Self::O),
            0x50 => Some(Self::P),
            0x51 => Some(Self::Q),
            0x52 => Some(Self::R),
            0x53 => Some(Self::S),
            0x54 => Some(Self::T),
            0x55 => Some(Self::U),
            0x56 => Some(Self::V),
            0x57 => Some(Self::W),
            0x58 => Some(Self::X),
            0x59 => Some(Self::Y),
            0x5A => Some(Self::Z),
            0x5B => Some(Self::LWin),
            0x5C | 0x5D => Some(Self::Fn),
            0xA0 => Some(Self::LShift),
            0xA1 => Some(Self::RShift),
            0xA2 => Some(Self::LCtrl),
            0xA3 => Some(Self::RCtrl),
            0xA4 => Some(Self::LAlt),
            0xA5 => Some(Self::RAlt),
            0xBA => Some(Self::Semicolon),
            0xBB => Some(Self::Equal),
            0xBC => Some(Self::Comma),
            0xBD => Some(Self::Minus),
            0xBE => Some(Self::Period),
            0xBF => Some(Self::Slash),
            0xC0 => Some(Self::Esc),
            0xDB => Some(Self::LBracket),
            0xDC => Some(Self::Backslash),
            0xDD => Some(Self::RBracket),
            0xDE => Some(Self::Quote),
            // 方向键与删除/翻页键映射到右区对应修饰键，保证游戏/导航按键同样同步拍打
            0x2E => Some(Self::Backspace),
            0x21..=0x28 => Some(Self::RCtrl),
            0x70..=0x7B => Some(Self::Fn),
            _ => None,
        }
    }
}

/// 供 60 FPS 渲染层零锁读取的打字实时快照。
#[derive(Debug, Clone)]
pub struct TypingSnapshot {
    pub tier: TypingTier,
    pub kps: f32,
    pub active_keys: HashSet<KeyId>,
    pub held_keys: HashSet<KeyId>,
    pub solo_clip: &'static str,
    pub solo_frame: usize,
    pub duo_clip: &'static str,
    pub duo_frame: usize,
    pub paw_down: bool,
    pub press_pulse: f32,
    pub total_presses: u64,
}

impl Default for TypingSnapshot {
    fn default() -> Self {
        Self {
            tier: TypingTier::Idle,
            kps: 0.0,
            active_keys: HashSet::new(),
            held_keys: HashSet::new(),
            solo_clip: "type_normal",
            solo_frame: 0,
            duo_clip: "type_normal",
            duo_frame: 0,
            paw_down: false,
            press_pulse: 0.0,
            total_presses: 0,
        }
    }
}

/// 实时键盘节奏与手速流汗状态机。
#[derive(Debug)]
pub struct TypingTracker {
    held_keys: HashSet<KeyId>,
    flash_until: HashMap<KeyId, Instant>,
    press_history: VecDeque<Instant>,
    last_press_at: Option<Instant>,
    last_zone: KeyZone,
    tier: TypingTier,
    peak_was_sweat: bool,
    sweat_hold_until: Option<Instant>,
    total_presses: u64,
}

impl Default for TypingTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl TypingTracker {
    const WINDOW_SECS: f32 = 3.0;
    const FLASH_DURATION: Duration = Duration::from_millis(145);
    const PAW_HOLD_MIN: Duration = Duration::from_millis(95);

    pub fn new() -> Self {
        Self {
            held_keys: HashSet::new(),
            flash_until: HashMap::new(),
            press_history: VecDeque::with_capacity(64),
            last_press_at: None,
            last_zone: KeyZone::LeftOuter,
            tier: TypingTier::Idle,
            peak_was_sweat: false,
            sweat_hold_until: None,
            total_presses: 0,
        }
    }

    pub fn reset(&mut self) {
        self.held_keys.clear();
        self.flash_until.clear();
        self.press_history.clear();
        self.last_press_at = None;
        self.tier = TypingTier::Idle;
        self.peak_was_sweat = false;
        self.sweat_hold_until = None;
    }

    pub fn record_key_event(&mut self, key: KeyId, is_down: bool, now: Instant) {
        if is_down {
            // 过滤按住不放产生的系统重复连发，确保每一击都对应真实按键动作
            let is_new_press = self.held_keys.insert(key);
            self.flash_until.insert(key, now + Self::FLASH_DURATION);
            if is_new_press {
                self.press_history.push_back(now);
                self.last_press_at = Some(now);
                self.total_presses = self.total_presses.saturating_add(1);

                let has_left = self.held_keys.iter().any(|k| k.is_left_side());
                let has_right = self.held_keys.iter().any(|k| k.is_right_side());
                self.last_zone = if key == KeyId::Space || (has_left && has_right) {
                    KeyZone::Both
                } else {
                    key.zone()
                };
            }
        } else {
            self.held_keys.remove(&key);
        }
        self.update_tier(now);
    }

    fn update_tier(&mut self, now: Instant) {
        let window = Duration::from_secs_f32(Self::WINDOW_SECS);
        while let Some(&front) = self.press_history.front() {
            if now.saturating_duration_since(front) > window {
                self.press_history.pop_front();
            } else {
                break;
            }
        }
        self.flash_until.retain(|_, &mut until| until > now);

        let kps = self.press_history.len() as f32 / Self::WINDOW_SECS;
        let burst_1s = self
            .press_history
            .iter()
            .rev()
            .take_while(|&&t| now.saturating_duration_since(t) <= Duration::from_secs(1))
            .count();

        let since_last = self
            .last_press_at
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or(Duration::from_secs(99));

        if kps >= 6.5 || burst_1s >= 8 {
            self.tier = TypingTier::Sweat;
            self.peak_was_sweat = true;
            self.sweat_hold_until = Some(now + Duration::from_millis(1600));
            return;
        }

        if since_last <= Duration::from_millis(650) {
            if self
                .sweat_hold_until
                .is_some_and(|hold_until| now < hold_until)
            {
                self.tier = TypingTier::Sweat;
            } else if kps >= 3.5 || burst_1s >= 5 {
                self.tier = TypingTier::Fast;
            } else {
                self.tier = TypingTier::Normal;
            }
            return;
        }

        // 刚从狂飙爆汗停下来 -> 播放 2.4 秒的「呼~擦汗缓口气」专属帧！
        if self.peak_was_sweat && since_last <= Duration::from_millis(3000) {
            self.tier = TypingTier::Cooldown;
            return;
        }

        if since_last > Duration::from_millis(1350) {
            self.tier = TypingTier::Idle;
            self.peak_was_sweat = false;
            self.sweat_hold_until = None;
        } else if self.tier == TypingTier::Sweat {
            self.tier = TypingTier::Cooldown;
        }
    }

    pub fn snapshot(&mut self, now: Instant) -> TypingSnapshot {
        self.update_tier(now);
        let kps = self.press_history.len() as f32 / Self::WINDOW_SECS;
        let since_last = self
            .last_press_at
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or(Duration::from_secs(99));

        let paw_down = !self.held_keys.is_empty() || since_last <= Self::PAW_HOLD_MIN;
        let press_pulse = if since_last < Duration::from_millis(120) {
            1.0 - (since_last.as_secs_f32() / 0.12)
        } else {
            0.0
        };

        let (solo_clip, solo_frame) = self.select_solo_frame(kps, paw_down);
        let (duo_clip, duo_frame) = self.select_duo_frame(kps, paw_down);

        let mut active_keys = self.held_keys.clone();
        for &key in self.flash_until.keys() {
            active_keys.insert(key);
        }

        TypingSnapshot {
            tier: self.tier,
            kps,
            active_keys,
            held_keys: self.held_keys.clone(),
            solo_clip,
            solo_frame,
            duo_clip,
            duo_frame,
            paw_down,
            press_pulse,
            total_presses: self.total_presses,
        }
    }

    /// 单熊正面视角帧映射（已按实图核对镜像左右方向）：
    /// - `type_normal`: 0=待机抬手, 1=画面右侧爪拍下, 2=画面左侧爪拍下, 3=双爪齐按
    /// - `type_fast`:   0=画面右侧外拍, 1=画面左侧外拍, 2=画面右侧内拍, 3=画面左侧内拍
    /// - `type_sweat`:  0=1汗画面右侧拍, 1=2汗>_<画面左侧拍, 2=3汗>_<双爪狂拍, 3=呼气擦汗
    fn select_solo_frame(&self, kps: f32, paw_down: bool) -> (&'static str, usize) {
        match self.tier {
            TypingTier::Idle => ("type_normal", 0),
            TypingTier::Cooldown => ("type_sweat", 3),
            TypingTier::Normal => {
                if !paw_down {
                    ("type_normal", 0)
                } else {
                    match self.last_zone {
                        KeyZone::LeftOuter | KeyZone::LeftInner => ("type_normal", 2),
                        KeyZone::RightInner | KeyZone::RightOuter => ("type_normal", 1),
                        KeyZone::Both => ("type_normal", 3),
                    }
                }
            }
            TypingTier::Fast => match self.last_zone {
                KeyZone::LeftOuter => ("type_fast", 1),
                KeyZone::LeftInner => ("type_fast", 3),
                KeyZone::RightInner => ("type_fast", 2),
                KeyZone::RightOuter => ("type_fast", 0),
                KeyZone::Both => {
                    if self.total_presses.is_multiple_of(2) {
                        ("type_fast", 3)
                    } else {
                        ("type_fast", 2)
                    }
                }
            },
            TypingTier::Sweat => {
                if kps >= 9.5 || self.last_zone == KeyZone::Both || self.held_keys.len() >= 2 {
                    ("type_sweat", 2)
                } else {
                    match self.last_zone {
                        KeyZone::LeftOuter | KeyZone::LeftInner => ("type_sweat", 1),
                        KeyZone::RightInner | KeyZone::RightOuter => ("type_sweat", 0),
                        KeyZone::Both => ("type_sweat", 2),
                    }
                }
            }
        }
    }

    /// 双熊并排视角帧映射（一二在画面左侧负责左半区，布布在画面右侧负责右半区）：
    /// - `type_normal`: 0=双熊待机, 1=一二拍左区, 2=布布拍右区, 3=双熊齐拍
    /// - `type_sweat`:  0=认真一二拍左, 1=认真布布拍右, 2=双熊爆汗狂拍, 3=双熊停手缓气
    fn select_duo_frame(&self, kps: f32, paw_down: bool) -> (&'static str, usize) {
        match self.tier {
            TypingTier::Idle => ("type_normal", 0),
            TypingTier::Cooldown => ("type_sweat", 3),
            TypingTier::Normal => {
                if !paw_down {
                    ("type_normal", 0)
                } else {
                    match self.last_zone {
                        KeyZone::LeftOuter | KeyZone::LeftInner => ("type_normal", 1),
                        KeyZone::RightInner | KeyZone::RightOuter => ("type_normal", 2),
                        KeyZone::Both => ("type_normal", 3),
                    }
                }
            }
            TypingTier::Fast => match self.last_zone {
                KeyZone::LeftOuter | KeyZone::LeftInner => ("type_sweat", 0),
                KeyZone::RightInner | KeyZone::RightOuter => ("type_sweat", 1),
                KeyZone::Both => {
                    if self.total_presses.is_multiple_of(2) {
                        ("type_sweat", 0)
                    } else {
                        ("type_sweat", 1)
                    }
                }
            },
            TypingTier::Sweat => {
                if kps >= 8.0 || self.last_zone == KeyZone::Both || !paw_down {
                    ("type_sweat", 2)
                } else if self.total_presses.is_multiple_of(3) {
                    match self.last_zone {
                        KeyZone::LeftOuter | KeyZone::LeftInner => ("type_sweat", 0),
                        KeyZone::RightInner | KeyZone::RightOuter => ("type_sweat", 1),
                        KeyZone::Both => ("type_sweat", 2),
                    }
                } else {
                    ("type_sweat", 2)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_rows_sum_to_standard_15_units() {
        for row in KEYBOARD_ROWS {
            let sum: f32 = row.iter().map(|k| k.width_units).sum();
            assert!((sum - 15.0).abs() < 0.01, "expected 15u row, got {sum}");
        }
    }

    #[test]
    fn typing_speed_escalates_to_sweat_and_cooldown() {
        let mut tracker = TypingTracker::new();
        let start = Instant::now();

        // 慢速按左侧 A 键 -> Normal + 画面左爪帧(index 2)
        tracker.record_key_event(KeyId::A, true, start);
        let snap = tracker.snapshot(start + Duration::from_millis(20));
        assert_eq!(snap.tier, TypingTier::Normal);
        assert_eq!((snap.solo_clip, snap.solo_frame), ("type_normal", 2));
        assert_eq!((snap.duo_clip, snap.duo_frame), ("type_normal", 1));
        assert!(snap.active_keys.contains(&KeyId::A));
        tracker.record_key_event(KeyId::A, false, start + Duration::from_millis(50));

        // 1 秒内猛敲 10 次 -> 触发 Sweat 狂飙流汗！
        let keys = [
            KeyId::A,
            KeyId::L,
            KeyId::S,
            KeyId::K,
            KeyId::D,
            KeyId::J,
            KeyId::F,
            KeyId::H,
            KeyId::G,
            KeyId::Space,
        ];
        for (i, &key) in keys.iter().enumerate() {
            let t = start + Duration::from_millis(200 + i as u64 * 70);
            tracker.record_key_event(key, true, t);
            tracker.record_key_event(key, false, t + Duration::from_millis(30));
        }
        let fast_snap = tracker.snapshot(start + Duration::from_millis(900));
        assert_eq!(fast_snap.tier, TypingTier::Sweat);
        assert_eq!(fast_snap.solo_clip, "type_sweat");

        // 停手 1 秒后进入 Cooldown（呼气擦汗帧）
        let cool_snap = tracker.snapshot(start + Duration::from_millis(2200));
        assert_eq!(cool_snap.tier, TypingTier::Cooldown);
        assert_eq!((cool_snap.solo_clip, cool_snap.solo_frame), ("type_sweat", 3));
        assert_eq!((cool_snap.duo_clip, cool_snap.duo_frame), ("type_sweat", 3));

        // 停手 4 秒后回到 Idle
        let idle_snap = tracker.snapshot(start + Duration::from_millis(5200));
        assert_eq!(idle_snap.tier, TypingTier::Idle);
    }
}
