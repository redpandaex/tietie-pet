//! 实时键盘同步打字引擎：
//! - 将 Windows 底层物理键码无痕映射为 60% ANSI 实体键帽（绝不记录、拼接或落盘文本内容）；
//! - 基于连续输入时长驱动克制可爱的三段情绪演化：
//!   - `Idle`（待机）
//!   - `Normal`（0~35s 日常打字，全程保持柔和微笑、只靠小爪灵动交替拍键）
//!   - `Fast`（35~60s 连续输入，切换克制专注小斜眉、无汗珠）
//!   - `Sweat`（≥60s 连续输入，轻挂 1 滴透亮淡蓝小汗珠，绝无夸张抓马表情）
//!   - `Cooldown`（连续输入 ≥60s 后停手，播放温柔弯眼微笑缓气帧再回待机）
//! - 单熊与双熊（一二左半区 + 布布右半区）各自维护独立手掌状态机，支持同侧连按瞬抬回弹与柔光拖尾/涟漪特效。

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

/// 单只熊当前爪子姿势（与 Bongo Cat 序列帧 `0..=3` 一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PawPose {
    /// 0: 双爪轻抬待机准备
    #[default]
    Up,
    /// 1: 画面右侧小爪拍下
    RightDown,
    /// 2: 画面左侧小爪拍下
    LeftDown,
    /// 3: 双爪同时拍下
    BothDown,
}

impl PawPose {
    pub const fn frame_index(self) -> usize {
        match self {
            Self::Up => 0,
            Self::RightDown => 1,
            Self::LeftDown => 2,
            Self::BothDown => 3,
        }
    }

    pub const fn is_down(self) -> bool {
        !matches!(self, Self::Up)
    }
}

/// 持续打字情绪状态机（按连续输入时长克制推进）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TypingTier {
    #[default]
    Idle,
    /// 0~35s 日常柔和打字
    Normal,
    /// 35~60s 持续输入轻度专注（无汗珠）
    Fast,
    /// ≥60s 持续输入温和微汗（1 滴小汗珠）
    Sweat,
    /// 60s+ 后停手温柔弯眼缓气
    Cooldown,
}

impl TypingTier {
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Idle => "待命中",
            Self::Normal => "打字中",
            Self::Fast => "专注中",
            Self::Sweat => "持续输入",
            Self::Cooldown => "缓口气",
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
    k(KeyId::Esc, "ESC", 1.0, true),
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
    k(KeyId::Backspace, "BS", 2.0, true),
];

pub const ROW_1: &[KeySpec] = &[
    k(KeyId::Tab, "TAB", 1.5, true),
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
    k(KeyId::CapsLock, "CAPS", 1.75, true),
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
    k(KeyId::Enter, "ENT", 2.25, true),
];

pub const ROW_3: &[KeySpec] = &[
    k(KeyId::LShift, "SHIFT", 2.25, true),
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
    k(KeyId::RShift, "SHIFT", 2.75, true),
];

pub const ROW_4: &[KeySpec] = &[
    k(KeyId::LCtrl, "CTRL", 1.25, true),
    k(KeyId::LWin, "WIN", 1.25, true),
    k(KeyId::LAlt, "ALT", 1.25, true),
    k(KeyId::Space, "", 6.25, false),
    k(KeyId::RAlt, "ALT", 1.25, true),
    k(KeyId::Fn, "FN", 1.25, true),
    k(KeyId::RCtrl, "CTRL", 2.5, true),
];

pub const KEYBOARD_ROWS: [&[KeySpec]; 5] = [ROW_0, ROW_1, ROW_2, ROW_3, ROW_4];

/// 返回任意 `KeyId` 在 5 行 15.0u 网格中的 `(行号, 行内键索引, 起始 u 偏移, 键宽 u)`，
/// 供渲染层在键帽精确中心叠加微光波纹与星点粒子。
pub fn key_layout_pos(key: KeyId) -> Option<(usize, usize, f32, f32)> {
    for (row_idx, row) in KEYBOARD_ROWS.iter().enumerate() {
        let mut cursor_u = 0.0f32;
        for (col_idx, spec) in row.iter().enumerate() {
            if spec.id == key {
                return Some((row_idx, col_idx, cursor_u, spec.width_units));
            }
            cursor_u += spec.width_units;
        }
    }
    None
}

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

/// 单次击键扩散的柔光涟漪与微光星点状态。
#[derive(Debug, Clone, Copy)]
pub struct KeyRipple {
    pub key: KeyId,
    /// 0.0（刚按下）→ 1.0（完全消散）
    pub progress: f32,
    /// 递增序号，用于确定星点微粒的自然散射方向
    pub seq: u64,
}

/// 供 60 FPS 渲染层读取的打字实时快照。
#[derive(Debug, Clone)]
pub struct TypingSnapshot {
    pub tier: TypingTier,
    pub kps: f32,
    /// 当前连续输入会话累计时长（秒），停顿超过 4.5s 自动归零
    pub continuous_secs: f32,
    pub active_keys: HashSet<KeyId>,
    pub held_keys: HashSet<KeyId>,
    /// 每个键帽的柔和背光余晖强度（0.0..=1.0），按住为 1.0、松手后 320ms 平滑消退
    pub key_glow: HashMap<KeyId, f32>,
    /// 最近 360ms 内的点击波纹与微光星点事件（最多保留 8 条）
    pub ripples: Vec<KeyRipple>,
    pub solo_clip: &'static str,
    pub solo_frame: usize,
    pub solo_pulse: f32,
    /// 双熊共用模式下：左侧一二（管左半区 + 空格左拍）独立动画帧与按压脉冲
    pub duo_yier_clip: &'static str,
    pub duo_yier_frame: usize,
    pub duo_yier_pulse: f32,
    /// 双熊共用模式下：右侧布布（管右半区 + 空格右拍）独立动画帧与按压脉冲
    pub duo_bubu_clip: &'static str,
    pub duo_bubu_frame: usize,
    pub duo_bubu_pulse: f32,
    pub paw_down: bool,
    pub press_pulse: f32,
    pub total_presses: u64,
}

impl Default for TypingSnapshot {
    fn default() -> Self {
        Self {
            tier: TypingTier::Idle,
            kps: 0.0,
            continuous_secs: 0.0,
            active_keys: HashSet::new(),
            held_keys: HashSet::new(),
            key_glow: HashMap::new(),
            ripples: Vec::new(),
            solo_clip: "type_normal",
            solo_frame: 0,
            solo_pulse: 0.0,
            duo_yier_clip: "type_normal",
            duo_yier_frame: 0,
            duo_yier_pulse: 0.0,
            duo_bubu_clip: "type_normal",
            duo_bubu_frame: 0,
            duo_bubu_pulse: 0.0,
            paw_down: false,
            press_pulse: 0.0,
            total_presses: 0,
        }
    }
}

/// 单只熊独立的手掌拍击与同侧连按回弹状态机。
#[derive(Debug, Default)]
struct BearPawTracker {
    pose: PawPose,
    last_press_at: Option<Instant>,
    rebound_until: Option<Instant>,
}

impl BearPawTracker {
    const PAW_HOLD_MIN: Duration = Duration::from_millis(95);
    const REBOUND_UP: Duration = Duration::from_millis(32);
    /// 若上一次同姿势拍击仍在下压期或刚抬起不足 2 帧（≤125ms），则补一个 32ms 瞬抬回弹避免视觉粘连
    const STILL_DOWN_REBOUND_WINDOW: Duration = Duration::from_millis(125);
    const PULSE_DURATION_SECS: f32 = 0.115;

    fn reset(&mut self) {
        self.pose = PawPose::Up;
        self.last_press_at = None;
        self.rebound_until = None;
    }

    fn on_press(&mut self, target_pose: PawPose, was_region_held: bool, now: Instant) {
        let still_visibly_down = was_region_held
            || self.last_press_at.is_some_and(|t| {
                now.saturating_duration_since(t) <= Self::STILL_DOWN_REBOUND_WINDOW
            });
        let needs_rebound = self.pose == target_pose && still_visibly_down;
        self.pose = target_pose;
        self.last_press_at = Some(now);
        self.rebound_until = if needs_rebound {
            Some(now + Self::REBOUND_UP)
        } else {
            None
        };
    }

    /// 计算此刻这只熊的实时爪势与微压脉冲（`>0` 向下轻拍，`<0` 同侧连按瞬抬回弹）。
    fn evaluate(&self, region_held: bool, now: Instant) -> (PawPose, f32) {
        if let Some(rebound_end) = self.rebound_until
            && now < rebound_end
        {
            return (PawPose::Up, -0.35);
        }

        let Some(pressed_at) = self.last_press_at else {
            return (PawPose::Up, 0.0);
        };

        let elapsed = now.saturating_duration_since(pressed_at);
        let active_down = region_held || elapsed <= Self::PAW_HOLD_MIN;
        if !active_down {
            return (PawPose::Up, 0.0);
        }

        // 若有同侧回弹，脉冲峰值在回弹落地瞬间重新拉满
        let slap_start = self.rebound_until.unwrap_or(pressed_at);
        let slap_secs = now.saturating_duration_since(slap_start).as_secs_f32();
        let pulse = (1.0 - slap_secs / Self::PULSE_DURATION_SECS).clamp(0.0, 1.0);
        (self.pose, pulse)
    }
}

#[derive(Debug, Clone, Copy)]
struct RippleEvent {
    key: KeyId,
    started_at: Instant,
    seq: u64,
}

/// 实时键盘节奏、连续输入 60s+ 微汗与双熊独立爪势状态机。
#[derive(Debug)]
pub struct TypingTracker {
    held_keys: HashSet<KeyId>,
    /// 记录每个键最近一次被触发（按下或松开）的时刻，用于计算 320ms 平滑背光余晖
    glow_released_at: HashMap<KeyId, Instant>,
    press_history: VecDeque<Instant>,
    ripples: VecDeque<RippleEvent>,
    streak_started_at: Option<Instant>,
    last_press_at: Option<Instant>,
    tier: TypingTier,
    reached_sweat: bool,
    solo_paw: BearPawTracker,
    duo_yier_paw: BearPawTracker,
    duo_bubu_paw: BearPawTracker,
    total_presses: u64,
}

impl Default for TypingTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl TypingTracker {
    const WINDOW_SECS: f32 = 3.0;
    const GLOW_DECAY: Duration = Duration::from_millis(320);
    const RIPPLE_DURATION: Duration = Duration::from_millis(360);
    const MAX_RIPPLES: usize = 8;
    /// 相邻两次击键间隔 ≤ 4.5s 视为同一次连续输入（思考/换行不会重置计时）
    const STREAK_BREAK_GAP: Duration = Duration::from_millis(4500);
    /// 连续输入满 35s 进入轻度专注（小斜眉、无汗珠）
    const FOCUS_THRESHOLD: Duration = Duration::from_secs(35);
    /// 连续输入满 60s 触发温和微汗（1 滴小汗珠）
    const SWEAT_THRESHOLD: Duration = Duration::from_secs(60);
    /// 停手超过 1.15s 回到自然待机
    const ACTIVE_IDLE_TIMEOUT: Duration = Duration::from_millis(1150);
    /// 60s+ 后停手 0.65s~4.2s 播放温柔弯眼缓气休息帧
    const COOLDOWN_START: Duration = Duration::from_millis(650);
    const COOLDOWN_END: Duration = Duration::from_millis(4200);

    pub fn new() -> Self {
        Self {
            held_keys: HashSet::new(),
            glow_released_at: HashMap::new(),
            press_history: VecDeque::with_capacity(64),
            ripples: VecDeque::with_capacity(Self::MAX_RIPPLES + 2),
            streak_started_at: None,
            last_press_at: None,
            tier: TypingTier::Idle,
            reached_sweat: false,
            solo_paw: BearPawTracker::default(),
            duo_yier_paw: BearPawTracker::default(),
            duo_bubu_paw: BearPawTracker::default(),
            total_presses: 0,
        }
    }

    pub fn reset(&mut self) {
        self.held_keys.clear();
        self.glow_released_at.clear();
        self.press_history.clear();
        self.ripples.clear();
        self.streak_started_at = None;
        self.last_press_at = None;
        self.tier = TypingTier::Idle;
        self.reached_sweat = false;
        self.solo_paw.reset();
        self.duo_yier_paw.reset();
        self.duo_bubu_paw.reset();
    }

    pub fn record_key_event(&mut self, key: KeyId, is_down: bool, now: Instant) {
        if is_down {
            // 在插入新键前记录各区域是否已有按住键，用于精准判断同侧连按是否需要瞬抬回弹
            let solo_was_held = !self.held_keys.is_empty();
            let yier_was_held = self
                .held_keys
                .iter()
                .any(|k| k.is_left_side() || *k == KeyId::Space);
            let bubu_was_held = self
                .held_keys
                .iter()
                .any(|k| k.is_right_side() || *k == KeyId::Space);

            // 过滤按住不放产生的系统重复连发，确保每一击都对应真实物理按键动作
            let is_new_press = self.held_keys.insert(key);
            self.glow_released_at.insert(key, now);

            if is_new_press {
                // 更新连续输入会话计时
                let streak_broken = self
                    .last_press_at
                    .is_none_or(|prev| now.saturating_duration_since(prev) > Self::STREAK_BREAK_GAP);
                if streak_broken || self.streak_started_at.is_none() {
                    self.streak_started_at = Some(now);
                    self.reached_sweat = false;
                }

                self.press_history.push_back(now);
                self.last_press_at = Some(now);
                self.total_presses = self.total_presses.saturating_add(1);

                self.ripples.push_back(RippleEvent {
                    key,
                    started_at: now,
                    seq: self.total_presses,
                });
                while self.ripples.len() > Self::MAX_RIPPLES {
                    self.ripples.pop_front();
                }

                self.dispatch_paw_press(key, solo_was_held, yier_was_held, bubu_was_held, now);
            }
        } else if self.held_keys.remove(&key) {
            self.glow_released_at.insert(key, now);
        }
        self.update_state(now);
    }

    fn dispatch_paw_press(
        &mut self,
        key: KeyId,
        solo_was_held: bool,
        yier_was_held: bool,
        bubu_was_held: bool,
        now: Instant,
    ) {
        // 1. 单熊模式：左半区拍画面左爪、右半区拍画面右爪、空格或双手齐按拍双爪
        let has_left = self.held_keys.iter().any(|k| k.is_left_side());
        let has_right = self.held_keys.iter().any(|k| k.is_right_side());
        let solo_pose = if key == KeyId::Space || (has_left && has_right) {
            PawPose::BothDown
        } else if key.is_left_side() {
            PawPose::LeftDown
        } else {
            PawPose::RightDown
        };
        self.solo_paw.on_press(solo_pose, solo_was_held, now);

        // 2. 双熊共用模式：一二管左半区（LeftOuter=左爪, LeftInner/Space=右爪）
        //    布布管右半区（RightInner/Space=左爪, RightOuter=右爪），两只熊完全独立、双手齐敲同步响应！
        let has_left_outer = self
            .held_keys
            .iter()
            .any(|k| k.zone() == KeyZone::LeftOuter);
        let has_left_inner = self
            .held_keys
            .iter()
            .any(|k| k.zone() == KeyZone::LeftInner);
        let has_right_inner = self
            .held_keys
            .iter()
            .any(|k| k.zone() == KeyZone::RightInner);
        let has_right_outer = self
            .held_keys
            .iter()
            .any(|k| k.zone() == KeyZone::RightOuter);

        match key.zone() {
            KeyZone::LeftOuter => {
                let pose = if has_left_inner {
                    PawPose::BothDown
                } else {
                    PawPose::LeftDown
                };
                self.duo_yier_paw.on_press(pose, yier_was_held, now);
            }
            KeyZone::LeftInner => {
                let pose = if has_left_outer {
                    PawPose::BothDown
                } else {
                    PawPose::RightDown
                };
                self.duo_yier_paw.on_press(pose, yier_was_held, now);
            }
            KeyZone::RightInner => {
                let pose = if has_right_outer {
                    PawPose::BothDown
                } else {
                    PawPose::LeftDown
                };
                self.duo_bubu_paw.on_press(pose, bubu_was_held, now);
            }
            KeyZone::RightOuter => {
                let pose = if has_right_inner {
                    PawPose::BothDown
                } else {
                    PawPose::RightDown
                };
                self.duo_bubu_paw.on_press(pose, bubu_was_held, now);
            }
            KeyZone::Both => {
                // 空格键：一二伸内侧右爪 + 布布伸内侧左爪，两只小熊一起拍向键盘中央空格！
                let yier_pose = if has_left_outer {
                    PawPose::BothDown
                } else {
                    PawPose::RightDown
                };
                let bubu_pose = if has_right_outer {
                    PawPose::BothDown
                } else {
                    PawPose::LeftDown
                };
                self.duo_yier_paw.on_press(yier_pose, yier_was_held, now);
                self.duo_bubu_paw.on_press(bubu_pose, bubu_was_held, now);
            }
        }
    }

    fn update_state(&mut self, now: Instant) {
        let window = Duration::from_secs_f32(Self::WINDOW_SECS);
        while let Some(&front) = self.press_history.front() {
            if now.saturating_duration_since(front) > window {
                self.press_history.pop_front();
            } else {
                break;
            }
        }
        while let Some(&front) = self.ripples.front() {
            if now.saturating_duration_since(front.started_at) >= Self::RIPPLE_DURATION {
                self.ripples.pop_front();
            } else {
                break;
            }
        }
        self.glow_released_at.retain(|key, &mut released_at| {
            self.held_keys.contains(key)
                || now.saturating_duration_since(released_at) < Self::GLOW_DECAY
        });

        let Some(last_press) = self.last_press_at else {
            self.tier = TypingTier::Idle;
            self.streak_started_at = None;
            self.reached_sweat = false;
            return;
        };

        let since_last = now.saturating_duration_since(last_press);

        // 超过 4.5s 未再打字：正式结束本次连续输入会话
        if since_last > Self::STREAK_BREAK_GAP {
            self.streak_started_at = None;
            self.reached_sweat = false;
            self.tier = TypingTier::Idle;
            return;
        }

        let streak = self
            .streak_started_at
            .map(|start| last_press.saturating_duration_since(start))
            .unwrap_or_default();

        if streak >= Self::SWEAT_THRESHOLD {
            self.reached_sweat = true;
        }

        // 连续输入 ≥60s 后停手 0.65s..4.2s -> 温柔弯眼笑缓口气
        if self.reached_sweat && since_last >= Self::COOLDOWN_START && self.held_keys.is_empty() {
            if since_last <= Self::COOLDOWN_END {
                self.tier = TypingTier::Cooldown;
            } else {
                self.tier = TypingTier::Idle;
            }
            return;
        }

        // 普通停手 > 1.15s 且无按住键 -> 柔和回归待机（但 4.5s 内继续打字仍无缝续上连续时长）
        if since_last > Self::ACTIVE_IDLE_TIMEOUT && self.held_keys.is_empty() {
            self.tier = TypingTier::Idle;
            return;
        }

        self.tier = if self.reached_sweat {
            TypingTier::Sweat
        } else if streak >= Self::FOCUS_THRESHOLD {
            TypingTier::Fast
        } else {
            TypingTier::Normal
        };
    }

    pub fn snapshot(&mut self, now: Instant) -> TypingSnapshot {
        self.update_state(now);

        let kps = self.press_history.len() as f32 / Self::WINDOW_SECS;
        let continuous_secs = match (self.streak_started_at, self.last_press_at) {
            (Some(start), Some(last))
                if now.saturating_duration_since(last) <= Self::STREAK_BREAK_GAP =>
            {
                last.saturating_duration_since(start).as_secs_f32()
            }
            _ => 0.0,
        };

        let any_held = !self.held_keys.is_empty();
        let left_or_space_held = self
            .held_keys
            .iter()
            .any(|k| k.is_left_side() || *k == KeyId::Space);
        let right_or_space_held = self
            .held_keys
            .iter()
            .any(|k| k.is_right_side() || *k == KeyId::Space);

        let (solo_pose, solo_pulse) = self.solo_paw.evaluate(any_held, now);
        let (yier_pose, yier_pulse) = self.duo_yier_paw.evaluate(left_or_space_held, now);
        let (bubu_pose, bubu_pulse) = self.duo_bubu_paw.evaluate(right_or_space_held, now);

        let (solo_clip, solo_frame) = Self::frame_for_tier(self.tier, solo_pose);
        let (duo_yier_clip, duo_yier_frame) = Self::frame_for_tier(self.tier, yier_pose);
        let (duo_bubu_clip, duo_bubu_frame) = Self::frame_for_tier(self.tier, bubu_pose);

        // 平滑衰减的每个键帽余晖强度（按住=1.0，松手后 320ms 二次缓出）
        let mut key_glow = HashMap::with_capacity(self.glow_released_at.len() + self.held_keys.len());
        let mut active_keys = self.held_keys.clone();
        for (&key, &released_at) in &self.glow_released_at {
            let intensity = if self.held_keys.contains(&key) {
                1.0
            } else {
                let ratio = (now.saturating_duration_since(released_at).as_secs_f32()
                    / Self::GLOW_DECAY.as_secs_f32())
                .clamp(0.0, 1.0);
                let inv = 1.0 - ratio;
                inv * inv
            };
            if intensity > 0.01 {
                key_glow.insert(key, intensity);
                if intensity > 0.25 {
                    active_keys.insert(key);
                }
            }
        }
        for &key in &self.held_keys {
            key_glow.insert(key, 1.0);
        }

        let ripple_total = Self::RIPPLE_DURATION.as_secs_f32();
        let ripples = self
            .ripples
            .iter()
            .filter_map(|ev| {
                let p = now.saturating_duration_since(ev.started_at).as_secs_f32() / ripple_total;
                if (0.0..1.0).contains(&p) {
                    Some(KeyRipple {
                        key: ev.key,
                        progress: p,
                        seq: ev.seq,
                    })
                } else {
                    None
                }
            })
            .collect();

        TypingSnapshot {
            tier: self.tier,
            kps,
            continuous_secs,
            active_keys,
            held_keys: self.held_keys.clone(),
            key_glow,
            ripples,
            solo_clip,
            solo_frame,
            solo_pulse,
            duo_yier_clip,
            duo_yier_frame,
            duo_yier_pulse: yier_pulse,
            duo_bubu_clip,
            duo_bubu_frame,
            duo_bubu_pulse: bubu_pulse,
            paw_down: solo_pose.is_down(),
            press_pulse: solo_pulse,
            total_presses: self.total_presses,
        }
    }

    /// 统一的 Bongo Cat 帧映射：
    /// - `type_normal` (0..=3): 柔和微笑 [抬手, 右爪拍, 左爪拍, 双爪拍]
    /// - `type_fast`   (0..=3): 轻度专注无汗 [抬手, 右爪拍, 左爪拍, 双爪拍]
    /// - `type_sweat`  (0..=4): 60s+ 恒定微汗 [抬手, 右爪拍, 左爪拍, 双爪拍, 弯眼缓气休息]
    fn frame_for_tier(tier: TypingTier, pose: PawPose) -> (&'static str, usize) {
        match tier {
            TypingTier::Idle => ("type_normal", 0),
            TypingTier::Normal => ("type_normal", pose.frame_index()),
            TypingTier::Fast => ("type_fast", pose.frame_index()),
            TypingTier::Sweat => ("type_sweat", pose.frame_index()),
            TypingTier::Cooldown => ("type_sweat", 4),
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
        assert!(key_layout_pos(KeyId::Space).is_some());
        assert!(key_layout_pos(KeyId::Enter).is_some());
    }

    #[test]
    fn sweat_triggers_only_after_60s_continuous_typing_and_cools_down() {
        let mut tracker = TypingTracker::new();
        let start = Instant::now();

        // 1 秒内猛敲 10 次 -> 仍保持克制 Normal，不会刚打字就爆汗或皱眉！
        let burst_keys = [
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
        for (i, &key) in burst_keys.iter().enumerate() {
            let t = start + Duration::from_millis(i as u64 * 80);
            tracker.record_key_event(key, true, t);
            tracker.record_key_event(key, false, t + Duration::from_millis(30));
        }
        let early = tracker.snapshot(start + Duration::from_millis(820));
        assert_eq!(early.tier, TypingTier::Normal);
        assert_eq!(early.solo_clip, "type_normal");

        // 持续稳定输入到 40s（每 1s 敲一次，未超过 4.5s 断连窗口）-> 进入轻度专注 Fast（无汗珠）
        for sec in 2..=40 {
            let t = start + Duration::from_secs(sec);
            let k = if sec % 2 == 0 { KeyId::A } else { KeyId::L };
            tracker.record_key_event(k, true, t);
            tracker.record_key_event(k, false, t + Duration::from_millis(40));
        }
        let focus_snap = tracker.snapshot(start + Duration::from_secs(40) + Duration::from_millis(20));
        assert_eq!(focus_snap.tier, TypingTier::Fast);
        assert_eq!(focus_snap.solo_clip, "type_fast");

        // 继续输入到 62s -> 触发温和微汗 Sweat！
        for sec in 41..=62 {
            let t = start + Duration::from_secs(sec);
            let k = if sec % 2 == 0 { KeyId::S } else { KeyId::K };
            tracker.record_key_event(k, true, t);
            tracker.record_key_event(k, false, t + Duration::from_millis(40));
        }
        let sweat_snap = tracker.snapshot(start + Duration::from_secs(62) + Duration::from_millis(20));
        assert_eq!(sweat_snap.tier, TypingTier::Sweat);
        assert_eq!(sweat_snap.solo_clip, "type_sweat");
        assert!(sweat_snap.continuous_secs >= 60.0);

        // 停手 1.2s -> 进入温柔弯眼缓气 Cooldown（type_sweat frame 4）
        let cool_snap =
            tracker.snapshot(start + Duration::from_secs(63) + Duration::from_millis(200));
        assert_eq!(cool_snap.tier, TypingTier::Cooldown);
        assert_eq!((cool_snap.solo_clip, cool_snap.solo_frame), ("type_sweat", 4));
        assert_eq!(
            (cool_snap.duo_yier_clip, cool_snap.duo_yier_frame),
            ("type_sweat", 4)
        );
        assert_eq!(
            (cool_snap.duo_bubu_clip, cool_snap.duo_bubu_frame),
            ("type_sweat", 4)
        );

        // 停手 5 秒后会话结束回到 Idle
        let idle_snap = tracker.snapshot(start + Duration::from_secs(67));
        assert_eq!(idle_snap.tier, TypingTier::Idle);
        assert_eq!(idle_snap.continuous_secs, 0.0);
    }

    #[test]
    fn same_side_rapid_taps_rebound_and_duo_bears_move_independently() {
        let mut tracker = TypingTracker::new();
        let t0 = Instant::now();

        // 双熊模式：按 LeftOuter (A) 仅触发一二左爪(2)，布布保持待机(0)
        tracker.record_key_event(KeyId::A, true, t0);
        let s1 = tracker.snapshot(t0 + Duration::from_millis(10));
        assert_eq!(s1.solo_frame, 2);
        assert_eq!(s1.duo_yier_frame, 2);
        assert_eq!(s1.duo_bubu_frame, 0);
        assert!(s1.key_glow.get(&KeyId::A).copied().unwrap_or(0.0) > 0.99);
        assert_eq!(s1.ripples.len(), 1);
        tracker.record_key_event(KeyId::A, false, t0 + Duration::from_millis(40));

        // 120ms 后同侧连按 S：前 32ms 瞬抬回弹(0)，之后重新拍下(2)，彻底不卡帧！
        let t1 = t0 + Duration::from_millis(120);
        tracker.record_key_event(KeyId::S, true, t1);
        let rebound = tracker.snapshot(t1 + Duration::from_millis(10));
        assert_eq!(rebound.solo_frame, 0);
        assert_eq!(rebound.duo_yier_frame, 0);
        let slapped = tracker.snapshot(t1 + Duration::from_millis(45));
        assert_eq!(slapped.solo_frame, 2);
        assert_eq!(slapped.duo_yier_frame, 2);

        // 此时按下右侧 RightOuter (L)：布布拍右爪(1)，一二也独立拍着左爪(2)
        let t2 = t1 + Duration::from_millis(50);
        tracker.record_key_event(KeyId::L, true, t2);
        let both_active = tracker.snapshot(t2 + Duration::from_millis(10));
        assert_eq!(both_active.duo_yier_frame, 2);
        assert_eq!(both_active.duo_bubu_frame, 1);

        // 按下 Space：一二拍内侧右爪(1)，布布拍内侧左爪(2)
        tracker.record_key_event(KeyId::S, false, t2 + Duration::from_millis(20));
        tracker.record_key_event(KeyId::L, false, t2 + Duration::from_millis(20));
        let t3 = t2 + Duration::from_millis(200);
        tracker.record_key_event(KeyId::Space, true, t3);
        let space_snap = tracker.snapshot(t3 + Duration::from_millis(10));
        assert_eq!(space_snap.solo_frame, 3);
        assert_eq!(space_snap.duo_yier_frame, 1);
        assert_eq!(space_snap.duo_bubu_frame, 2);
    }
}
