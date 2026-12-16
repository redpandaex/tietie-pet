use serde::{Deserialize, Serialize};

use crate::{BearKind, Facing, PetAction};

/// 屏幕可用工作区（逻辑像素，自动避开任务栏）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkArea {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for WorkArea {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            width: 1920.0,
            height: 1040.0,
        }
    }
}

impl WorkArea {
    pub fn right(self) -> f32 {
        self.left + self.width
    }

    pub fn bottom(self) -> f32 {
        self.top + self.height
    }
}

/// 桌宠可站立与漫步的水平支撑面（例如吸附在某个应用窗口顶边上）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerchSurface {
    /// 支撑面左边界（逻辑像素）
    pub left: f32,
    /// 支撑面右边界（逻辑像素）
    pub right: f32,
    /// 支撑面顶边 Y 坐标（逻辑像素，小熊脚底贴合在此线）
    pub top_y: f32,
}

/// 宠物窗口尺寸与物理参数配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetConfig {
    /// 浮窗逻辑尺寸（正方形，默认 180×180）。
    pub window_size: f32,
    /// 脚底距离窗口底边的像素补偿，使小熊刚好踩在任务栏上沿。
    pub floor_overlap: f32,
    /// 漫步水平速度（逻辑 px / s）。
    pub walk_speed: f32,
    /// 重力加速度（逻辑 px / s²）。
    pub gravity: f32,
}

impl Default for PetConfig {
    fn default() -> Self {
        Self {
            window_size: 180.0,
            floor_overlap: 12.0,
            walk_speed: 62.0,
            gravity: 1680.0,
        }
    }
}

/// 每一帧物理步进的输出。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepOutcome {
    /// 窗口位置是否变化（变化时才调用 OS 的 SetWindowPos）。
    pub window_moved: bool,
    /// 动作状态是否发生切换。
    pub action_changed: bool,
}

/// 单个角色的离线状态机 + 轻量 2D 物理模拟（纯 Rust，可完整单测）。
#[derive(Debug, Clone)]
pub struct PetSimulation {
    pub kind: BearKind,
    pub config: PetConfig,
    pub work_area: WorkArea,
    /// 当前挂载的窗口顶边支撑面；为 `None` 时默认站在屏幕任务栏上沿。
    pub perch: Option<PerchSurface>,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing: Facing,
    pub action: PetAction,
    pub patrol_enabled: bool,
    /// Squash & Stretch 横纵形变系数（1.0 = 原始比例，含着陆压扁回弹）。
    pub scale_x: f32,
    pub scale_y: f32,
    /// 60 FPS 连续动画叠加形变与位姿偏移（走路弹跳、呼吸、生气微颤）。
    pub render_scale_x: f32,
    pub render_scale_y: f32,
    pub bob_y: f32,
    /// 拖拽晃动或生气抖动水平偏移（像素）。
    pub drag_sway_x: f32,
    /// 短时气泡文案。
    pub bubble: Option<String>,
    bubble_remaining: f32,
    state_elapsed: f32,
    motion_time: f32,
    next_decision_at: f32,
    recent_pokes: u8,
    since_last_poke: f32,
    next_pat_line: usize,
    rng_state: u32,
}

impl PetSimulation {
    pub fn new(kind: BearKind, work_area: WorkArea, initial_x: f32, config: PetConfig) -> Self {
        let floor_y = Self::floor_y_for(work_area, config);
        let clamped_x = Self::clamp_x_for(initial_x, work_area, config);
        let seed = match kind {
            BearKind::Yier => 0x5949_4552,
            BearKind::Bubu => 0x4255_4255,
        };
        let mut sim = Self {
            kind,
            config,
            work_area,
            perch: None,
            x: clamped_x,
            y: floor_y,
            vx: 0.0,
            vy: 0.0,
            facing: match kind {
                BearKind::Yier => Facing::Right,
                BearKind::Bubu => Facing::Left,
            },
            action: PetAction::Idle,
            patrol_enabled: true,
            scale_x: 1.0,
            scale_y: 1.0,
            render_scale_x: 1.0,
            render_scale_y: 1.0,
            bob_y: 0.0,
            drag_sway_x: 0.0,
            bubble: None,
            bubble_remaining: 0.0,
            state_elapsed: 0.0,
            motion_time: match kind {
                BearKind::Yier => 0.0,
                BearKind::Bubu => 1.1,
            },
            next_decision_at: 2.2,
            recent_pokes: 0,
            since_last_poke: 10.0,
            next_pat_line: 0,
            rng_state: seed,
        };
        sim.next_decision_at = 1.6 + sim.next_unit_f32() * 1.8;
        sim
    }

    pub fn floor_y(&self) -> f32 {
        Self::floor_y_for(self.work_area, self.config)
    }

    /// 当前站立支撑面（任务栏地板或挂载窗口顶边）对应的浮窗顶边 Y 坐标。
    pub fn surface_floor_y(&self) -> f32 {
        if let Some(perch) = self.perch {
            perch.top_y - self.config.window_size + self.config.floor_overlap
        } else {
            self.floor_y()
        }
    }

    /// 当前站立支撑面的水平可活动范围 `(min_x, max_x)`。
    pub fn surface_bounds_x(&self) -> (f32, f32) {
        if let Some(perch) = self.perch {
            let win_w = self.config.window_size;
            let min_x = perch.left - win_w * 0.14;
            let max_x = perch.right - win_w * 0.86;
            if max_x >= min_x {
                (min_x, max_x)
            } else {
                let centered = (perch.left + perch.right - win_w) * 0.5;
                (centered, centered)
            }
        } else {
            let min_x = self.work_area.left;
            let max_x = (self.work_area.right() - self.config.window_size).max(min_x);
            (min_x, max_x)
        }
    }

    /// 将桌宠吸附到目标窗口顶边，并触发 Q 弹着陆微动画。
    pub fn dock_to_perch(&mut self, perch: PerchSurface) {
        self.perch = Some(perch);
        let (min_x, max_x) = self.surface_bounds_x();
        self.x = self.x.clamp(min_x, max_x);
        self.y = self.surface_floor_y();
        self.vx = 0.0;
        self.vy = 0.0;
        self.drag_sway_x = 0.0;
        self.scale_x = 1.16;
        self.scale_y = 0.84;
        self.set_action(PetAction::LandBounce);
    }

    /// 宿主窗口移动或缩放时同步更新支撑面，让桌宠保持相对水平位置平滑跟随。
    pub fn update_perch(&mut self, next: PerchSurface) {
        let prev_left = self.perch.map(|p| p.left).unwrap_or(next.left);
        let dx = next.left - prev_left;
        self.perch = Some(next);
        let (min_x, max_x) = self.surface_bounds_x();
        self.x = (self.x + dx).clamp(min_x, max_x);
        if !matches!(self.action, PetAction::Drag | PetAction::Fall) {
            self.y = self.surface_floor_y();
        }
    }

    /// 解除窗口挂载；`start_fall` 为 true 且当前悬空时自然下落回任务栏。
    pub fn undock(&mut self, start_fall: bool) {
        if self.perch.take().is_none() {
            return;
        }
        self.x = Self::clamp_x_for(self.x, self.work_area, self.config);
        if start_fall && self.y < self.floor_y() - 2.0 {
            self.vx = 0.0;
            self.vy = 0.0;
            self.drag_sway_x = 0.0;
            self.set_action(PetAction::Fall);
        } else if !matches!(self.action, PetAction::Drag | PetAction::Fall) {
            self.y = self.floor_y();
        }
    }

    fn floor_y_for(work_area: WorkArea, config: PetConfig) -> f32 {
        work_area.bottom() - config.window_size + config.floor_overlap
    }

    fn clamp_x_for(x: f32, work_area: WorkArea, config: PetConfig) -> f32 {
        let min_x = work_area.left;
        let max_x = (work_area.right() - config.window_size).max(min_x);
        x.clamp(min_x, max_x)
    }

    pub fn set_work_area(&mut self, work_area: WorkArea) {
        let was_on_floor = self.perch.is_none() && (self.y - self.floor_y()).abs() <= 4.0;
        self.work_area = work_area;
        if self.perch.is_none() {
            self.x = Self::clamp_x_for(self.x, self.work_area, self.config);
            if was_on_floor && !matches!(self.action, PetAction::Drag | PetAction::Fall) {
                self.y = self.floor_y();
            }
        }
    }

    pub fn set_window_size(&mut self, window_size: f32) {
        self.config.window_size = window_size.clamp(120.0, 320.0);
        self.config.floor_overlap = (self.config.window_size * 0.068).round();
        let (min_x, max_x) = self.surface_bounds_x();
        self.x = self.x.clamp(min_x, max_x);
        if !matches!(self.action, PetAction::Drag | PetAction::Fall) {
            self.y = self.surface_floor_y();
        }
    }

    pub fn set_patrol_enabled(&mut self, enabled: bool) {
        self.patrol_enabled = enabled;
        if !enabled && self.action == PetAction::Walk {
            self.set_action(PetAction::Idle);
            self.vx = 0.0;
        }
    }

    pub fn snap_to_floor(&mut self) {
        self.perch = None;
        self.x = Self::clamp_x_for(self.x, self.work_area, self.config);
        self.y = self.floor_y();
        self.vx = 0.0;
        self.vy = 0.0;
        self.drag_sway_x = 0.0;
        self.set_action(PetAction::LandBounce);
    }

    pub fn begin_drag(&mut self) {
        self.perch = None;
        self.vx = 0.0;
        self.vy = 0.0;
        self.set_action(PetAction::Drag);
        self.scale_x = 0.94;
        self.scale_y = 1.08;
        let line = match self.kind {
            BearKind::Yier => "呜哇别晃我~",
            BearKind::Bubu => "抓稳一点哦",
        };
        self.show_bubble(line, 1.8);
    }

    pub fn update_drag(&mut self, target_x: f32, target_y: f32, dt: f32) {
        let dt = dt.max(0.004);
        let dx = target_x - self.x;
        let dy = target_y - self.y;
        self.vx = (dx / dt).clamp(-900.0, 900.0);
        self.vy = (dy / dt).clamp(-900.0, 900.0);
        self.x = target_x;
        self.y = target_y;
        if dx.abs() > 1.5 {
            self.facing = if dx > 0.0 {
                Facing::Right
            } else {
                Facing::Left
            };
        }
        self.drag_sway_x = (self.vx * 0.014).clamp(-10.0, 10.0);
    }

    pub fn end_drag(&mut self) {
        self.drag_sway_x = 0.0;
        if self.y < self.floor_y() - 2.0 {
            self.set_action(PetAction::Fall);
        } else {
            self.y = self.floor_y();
            self.vx = 0.0;
            self.vy = 0.0;
            self.set_action(PetAction::LandBounce);
        }
    }

    pub fn action_elapsed(&self) -> f32 {
        self.state_elapsed
    }

    pub fn start_nap(&mut self) {
        let duration = 5.0 + self.next_unit_f32() * 4.0;
        self.start_nap_for(duration);
    }

    /// 手动触发的小睡持续更久（约 24~32 秒），轻点或其它互动可随时叫醒。
    pub fn start_manual_nap(&mut self) {
        let duration = 24.0 + self.next_unit_f32() * 8.0;
        self.start_nap_for(duration);
    }

    fn start_nap_for(&mut self, duration_secs: f32) {
        if matches!(self.action, PetAction::Drag | PetAction::Fall) {
            return;
        }
        self.vx = 0.0;
        self.bubble = None;
        self.bubble_remaining = 0.0;
        self.set_action(PetAction::Sleep);
        self.next_decision_at = duration_secs;
    }

    /// 仅推进气泡倒计时（供单熊键盘、捉迷藏或小剧场期间使用，避免冻结过期气泡）。
    pub fn tick_bubble(&mut self, raw_dt: f32) {
        let dt = raw_dt.clamp(0.001, 0.05);
        if self.bubble_remaining > 0.0 {
            self.bubble_remaining -= dt;
            if self.bubble_remaining <= 0.0 {
                self.bubble = None;
                self.bubble_remaining = 0.0;
            }
        }
    }

    /// 轻点摸头 / 连续戳互动。
    pub fn on_pat(&mut self) {
        if matches!(self.action, PetAction::Drag | PetAction::Fall) {
            self.show_bubble("等我脚脚着地~", 1.6);
            return;
        }
        let was_asleep = self.action == PetAction::Sleep;
        if self.since_last_poke <= 1.2 {
            self.recent_pokes = self.recent_pokes.saturating_add(1);
        } else {
            self.recent_pokes = 1;
        }
        self.since_last_poke = 0.0;
        self.vx = 0.0;

        if self.recent_pokes >= 5 {
            self.recent_pokes = 0;
            self.set_action(PetAction::Angry);
            self.scale_x = 1.12;
            self.scale_y = 0.90;
            let line = match self.kind {
                BearKind::Yier => "哼！别一直戳我啦！",
                BearKind::Bubu => "再戳就要收走零食了…",
            };
            self.show_bubble(line, 2.4);
        } else {
            self.set_action(PetAction::Happy);
            self.scale_x = 1.09;
            self.scale_y = 0.92;
            let line = if was_asleep {
                match self.kind {
                    BearKind::Yier => "唔……再眯一小会儿。",
                    BearKind::Bubu => "醒啦，给你挪个位置。",
                }
            } else {
                let lines = match self.kind {
                    BearKind::Yier => ["嘿嘿，再摸一下嘛。", "耳朵痒痒的~", "把脸也给你蹭蹭。"],
                    BearKind::Bubu => ["往这边靠一点。", "这只爪爪借你牵。", "给你留了块小饼干。"],
                };
                let line = lines[self.next_pat_line];
                self.next_pat_line = (self.next_pat_line + 1) % lines.len();
                line
            };
            self.show_bubble(line, 2.2);
        }
    }

    /// 每次投喂都从头播放进食。悬空时继续拖拽或落地，仅由浮窗显示回应。
    pub fn start_eating(&mut self) -> bool {
        if matches!(self.action, PetAction::Drag | PetAction::Fall) {
            return false;
        }
        self.vx = 0.0;
        self.set_action(PetAction::Eat);
        true
    }

    /// 触发短时双熊贴贴动作（Phase 0 预览，Phase 1 完整接入距离判定与专属双人帧）。
    pub fn trigger_happy_greet(&mut self, text: impl Into<String>) {
        self.vx = 0.0;
        self.set_action(PetAction::Happy);
        self.scale_x = 1.08;
        self.scale_y = 0.93;
        self.show_bubble(text, 2.4);
    }

    pub fn show_bubble(&mut self, text: impl Into<String>, duration_secs: f32) {
        self.bubble = Some(text.into());
        self.bubble_remaining = duration_secs;
    }

    /// 推进一帧模拟（推荐 60Hz，dt 限幅到 0.05s 避免休眠唤醒瞬间瞬移）。
    pub fn step(&mut self, raw_dt: f32) -> StepOutcome {
        let dt = raw_dt.clamp(0.001, 0.05);
        let prev_x = self.x;
        let prev_y = self.y;
        let prev_action = self.action;

        self.state_elapsed += dt;
        self.motion_time += dt;
        self.since_last_poke += dt;
        if self.bubble_remaining > 0.0 {
            self.bubble_remaining -= dt;
            if self.bubble_remaining <= 0.0 {
                self.bubble = None;
            }
        }

        // 平滑恢复 Q 弹形变到 (1.0, 1.0)
        let recover = (dt * 11.0).min(1.0);
        self.scale_x += (1.0 - self.scale_x) * recover;
        self.scale_y += (1.0 - self.scale_y) * recover;

        match self.action {
            PetAction::Drag => {
                // 悬空拖拽时微微拉长 + 轻微摇晃
                let sway = (self.state_elapsed * 9.0).sin() * 3.5;
                self.drag_sway_x += (sway - self.drag_sway_x) * (dt * 8.0).min(1.0);
                self.scale_x += (0.95 - self.scale_x) * recover;
                self.scale_y += (1.06 - self.scale_y) * recover;
            }
            PetAction::Fall => {
                self.vy += self.config.gravity * dt;
                self.x += self.vx * dt;
                self.y += self.vy * dt;
                self.vx *= (1.0 - 2.4 * dt).max(0.0);

                // 空中拉伸感
                self.scale_x = 0.93;
                self.scale_y = 1.08;

                // 水平撞边反弹
                let min_x = self.work_area.left;
                let max_x = (self.work_area.right() - self.config.window_size).max(min_x);
                if self.x < min_x {
                    self.x = min_x;
                    self.vx = self.vx.abs() * 0.45;
                } else if self.x > max_x {
                    self.x = max_x;
                    self.vx = -self.vx.abs() * 0.45;
                }

                let floor_y = self.floor_y();
                if self.y >= floor_y {
                    self.y = floor_y;
                    self.vx = 0.0;
                    self.vy = 0.0;
                    // 落地瞬间压扁（Squash）
                    self.scale_x = 1.22;
                    self.scale_y = 0.78;
                    self.set_action(PetAction::LandBounce);
                }
            }
            PetAction::LandBounce => {
                if self.state_elapsed >= 0.36 {
                    self.set_action(PetAction::Idle);
                    self.next_decision_at = 1.8 + self.next_unit_f32() * 2.2;
                }
            }
            PetAction::Happy => {
                if self.state_elapsed >= 2.0 {
                    self.set_action(PetAction::Idle);
                    self.next_decision_at = 2.0 + self.next_unit_f32() * 2.5;
                }
            }
            PetAction::Angry => {
                if self.state_elapsed >= 2.2 {
                    self.set_action(PetAction::Idle);
                    self.next_decision_at = 2.4 + self.next_unit_f32() * 2.0;
                }
            }
            PetAction::Sleep => {
                if self.state_elapsed >= self.next_decision_at {
                    self.set_action(PetAction::Idle);
                    self.next_decision_at = 2.5 + self.next_unit_f32() * 2.5;
                }
            }
            PetAction::Idle => {
                self.y = self.surface_floor_y();
                if self.state_elapsed >= self.next_decision_at {
                    let roll = self.next_unit_f32();
                    let (bound_min, bound_max) = self.surface_bounds_x();
                    let can_walk = self.patrol_enabled && (bound_max - bound_min) >= 24.0;
                    if can_walk && roll < 0.65 {
                        // 决定向左或向右漫步（在窗口顶边上同样可优雅往返）
                        let margin = if self.perch.is_some() { 6.0 } else { 40.0 };
                        let min_x = (bound_min + margin).min(bound_max);
                        let max_x = (bound_max - margin).max(min_x);
                        let dir = if self.x <= min_x {
                            Facing::Right
                        } else if self.x >= max_x || self.next_unit_f32() < 0.5 {
                            Facing::Left
                        } else {
                            Facing::Right
                        };
                        self.facing = dir;
                        self.vx = match dir {
                            Facing::Left => -self.config.walk_speed,
                            Facing::Right => self.config.walk_speed,
                        };
                        self.set_action(PetAction::Walk);
                        self.next_decision_at = if self.perch.is_some() {
                            1.8 + self.next_unit_f32() * 2.6
                        } else {
                            2.4 + self.next_unit_f32() * 3.8
                        };
                    } else if roll > 0.86 {
                        self.start_nap();
                    } else {
                        self.state_elapsed = 0.0;
                        self.next_decision_at = 2.2 + self.next_unit_f32() * 2.8;
                    }
                }
            }
            PetAction::Walk => {
                let (min_x, max_x) = self.surface_bounds_x();
                if !self.patrol_enabled || (max_x - min_x) < 16.0 {
                    self.vx = 0.0;
                    self.set_action(PetAction::Idle);
                } else {
                    self.y = self.surface_floor_y();
                    self.x += self.vx * dt;

                    if self.x <= min_x {
                        self.x = min_x;
                        self.facing = Facing::Right;
                        self.vx = self.config.walk_speed;
                    } else if self.x >= max_x {
                        self.x = max_x;
                        self.facing = Facing::Left;
                        self.vx = -self.config.walk_speed;
                    }

                    if self.state_elapsed >= self.next_decision_at {
                        self.vx = 0.0;
                        self.set_action(PetAction::Idle);
                        self.next_decision_at = 2.2 + self.next_unit_f32() * 3.2;
                    }
                }
            }
            PetAction::Eat | PetAction::Hug | PetAction::SnackShare => {
                if self.state_elapsed >= 2.6 {
                    self.set_action(PetAction::Idle);
                    self.next_decision_at = 2.5;
                }
            }
        }

        self.update_continuous_motion();

        let window_moved =
            (self.x - prev_x).abs() >= 0.25 || (self.y - prev_y).abs() >= 0.25;
        StepOutcome {
            window_moved,
            action_changed: self.action != prev_action,
        }
    }

    /// 60 FPS 连续弹性微动画：在少量手绘关键帧上叠加丝滑呼吸、迈步弹跳弧线与情绪微颤。
    fn update_continuous_motion(&mut self) {
        let t = self.motion_time;
        let st = self.state_elapsed;
        let (mut anim_sx, mut anim_sy, mut bob) = (1.0f32, 1.0f32, 0.0f32);

        match self.action {
            PetAction::Idle => {
                let breath = (t * 2.6).sin();
                anim_sx = 1.0 - 0.016 * breath;
                anim_sy = 1.0 + 0.022 * breath;
                self.drag_sway_x *= 0.85;
            }
            PetAction::Walk => {
                // 配合 8 帧真实迈步序列帧，仅叠加轻柔 3px 步态起伏与 2% 弹性
                let hop = (t * 4.8 * std::f32::consts::PI).sin().abs();
                bob = hop * 3.0;
                anim_sx = 1.0 - 0.018 * (hop - 0.5);
                anim_sy = 1.0 + 0.022 * (hop - 0.5);
                self.drag_sway_x *= 0.82;
            }
            PetAction::Happy => {
                // 4 帧跳跃原画已自带蓄力→起跳→最高点→落地弧线，代码层只补 2.5px 柔和回弹
                let hop = (st * 7.2).sin().abs();
                bob = hop * 2.5;
                anim_sx = 1.0 - 0.016 * (hop - 0.5);
                anim_sy = 1.0 + 0.018 * (hop - 0.5);
                self.drag_sway_x = (st * 6.0).cos() * 1.1;
            }
            PetAction::Angry => {
                // 气鼓鼓轻微膨胀 + 高频小震动
                anim_sx = 1.045;
                anim_sy = 0.96;
                self.drag_sway_x = (st * 36.0).sin() * 2.6;
            }
            PetAction::Sleep => {
                // 慢速深呼吸起伏
                let deep = (t * 1.55).sin();
                anim_sx = 1.0 + 0.03 * deep;
                anim_sy = 1.0 - 0.024 * deep;
                self.drag_sway_x *= 0.85;
            }
            PetAction::Eat => {
                let chew = (st * 5.2).sin().abs();
                bob = chew * 2.5;
                anim_sx = 1.0 + 0.02 * (st * 5.2).cos();
                anim_sy = 1.0 - 0.02 * (st * 5.2).cos();
                self.drag_sway_x = (st * 3.0).sin() * 1.5;
            }
            PetAction::Drag | PetAction::Fall | PetAction::LandBounce => {}
            PetAction::Hug | PetAction::SnackShare => {
                self.drag_sway_x = (st * 4.0).sin() * 2.2;
            }
        }

        self.render_scale_x = (self.scale_x * anim_sx).clamp(0.78, 1.26);
        self.render_scale_y = (self.scale_y * anim_sy).clamp(0.76, 1.24);
        self.bob_y = bob;
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.config.window_size * 0.5
    }

    pub fn horizontal_distance_to(&self, other: &Self) -> f32 {
        (self.center_x() - other.center_x()).abs()
    }

    fn set_action(&mut self, next: PetAction) {
        self.action = next;
        self.state_elapsed = 0.0;
        if self.motion_time > 3600.0 && matches!(next, PetAction::Idle) {
            self.motion_time = 0.0;
        }
    }

    /// 轻量确定性 Xorshift32，避免核心 crate 强依赖外部 RNG。
    fn next_unit_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x as f32) / (u32::MAX as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_from_midair_falls_and_bounces_on_floor() {
        let area = WorkArea {
            left: 0.0,
            top: 0.0,
            width: 1920.0,
            height: 1040.0,
        };
        let mut sim = PetSimulation::new(BearKind::Yier, area, 500.0, PetConfig::default());
        sim.begin_drag();
        sim.update_drag(600.0, 200.0, 0.016);
        sim.end_drag();
        assert_eq!(sim.action, PetAction::Fall);

        let mut hit_bounce = false;
        for _ in 0..180 {
            sim.step(0.016);
            if sim.action == PetAction::LandBounce {
                hit_bounce = true;
                break;
            }
        }
        assert!(hit_bounce, "expected pet to land with bounce");
        assert!((sim.y - sim.floor_y()).abs() < 0.01);
        assert!(sim.scale_x > 1.05 && sim.scale_y < 0.95);
    }

    #[test]
    fn rapid_pokes_trigger_angry_state() {
        let mut sim = PetSimulation::new(
            BearKind::Bubu,
            WorkArea::default(),
            400.0,
            PetConfig::default(),
        );
        for _ in 0..4 {
            sim.on_pat();
            assert_eq!(sim.action, PetAction::Happy);
        }
        sim.on_pat();
        assert_eq!(sim.action, PetAction::Angry);
    }

    #[test]
    fn napping_on_a_perch_stays_anchored_until_woken_or_picked_up() {
        let mut sim = PetSimulation::new(
            BearKind::Yier, WorkArea::default(), 400.0, PetConfig::default(),
        );
        let ledge = PerchSurface { left: 300.0, right: 960.0, top_y: 420.0 };
        sim.dock_to_perch(ledge);
        sim.start_nap();
        sim.update_perch(PerchSurface { top_y: 475.0, ..ledge });
        sim.step(0.016);
        assert_eq!(sim.action, PetAction::Sleep);
        assert_eq!(sim.y, sim.surface_floor_y());
        sim.on_pat();
        assert_eq!(sim.action, PetAction::Happy);
        sim.start_nap();
        sim.begin_drag();
        sim.start_nap();
        assert_eq!(sim.action, PetAction::Drag);
    }

    #[test]
    fn manual_nap_lasts_longer_and_tick_bubble_expires_without_moving() {
        let mut sim =
            PetSimulation::new(BearKind::Yier, WorkArea::default(), 400.0, PetConfig::default());
        sim.start_manual_nap();
        for _ in 0..240 {
            sim.step(0.05);
        }
        assert_eq!(sim.action, PetAction::Sleep);
        sim.show_bubble("测试气泡", 0.1);
        let pos = (sim.x, sim.y);
        sim.tick_bubble(0.05);
        assert!(sim.bubble.is_some());
        sim.tick_bubble(0.05);
        assert!(sim.bubble.is_none());
        assert_eq!((sim.x, sim.y), pos);
    }

    #[test]
    fn waking_and_regular_pats_have_distinct_reactions() {
        let mut wake_lines = Vec::new();
        for kind in [BearKind::Yier, BearKind::Bubu] {
            let mut sim =
                PetSimulation::new(kind, WorkArea::default(), 400.0, PetConfig::default());
            sim.set_action(PetAction::Sleep);
            sim.on_pat();
            assert_eq!(sim.action, PetAction::Happy);
            let wake_line = sim.bubble.clone().unwrap();
            sim.on_pat();
            let first = sim.bubble.clone().unwrap();
            sim.on_pat();
            assert_ne!(sim.bubble.as_deref(), Some(first.as_str()));
            assert_ne!(first, wake_line);
            wake_lines.push(wake_line);
        }
        assert_ne!(wake_lines[0], wake_lines[1]);
    }

    #[test]
    fn feeding_restarts_a_full_eating_cycle() {
        let mut sim = PetSimulation::new(
            BearKind::Yier,
            WorkArea::default(),
            400.0,
            PetConfig::default(),
        );
        sim.state_elapsed = 8.0;
        for _ in 0..2 {
            assert!(sim.start_eating());
            for _ in 0..50 {
                sim.step(0.05);
            }
            assert_eq!(sim.action, PetAction::Eat);
        }
        for _ in 0..4 {
            sim.step(0.05);
        }
        assert_eq!(sim.action, PetAction::Idle);
    }

    #[test]
    fn interactions_leave_drag_and_fall_in_motion() {
        let mut sim = PetSimulation::new(
            BearKind::Bubu,
            WorkArea::default(),
            400.0,
            PetConfig::default(),
        );
        sim.begin_drag();
        sim.update_drag(480.0, 200.0, 0.016);
        let velocity = (sim.vx, sim.vy);
        assert!(!sim.start_eating());
        sim.on_pat();
        assert_eq!(sim.action, PetAction::Drag);
        sim.end_drag();
        assert!(!sim.start_eating());
        sim.on_pat();
        assert_eq!(sim.action, PetAction::Fall);
        assert_eq!((sim.vx, sim.vy), velocity);
    }

    #[test]
    fn patrol_turns_around_at_screen_edges() {
        let area = WorkArea {
            left: 0.0,
            top: 0.0,
            width: 400.0,
            height: 800.0,
        };
        let mut sim = PetSimulation::new(BearKind::Yier, area, 0.0, PetConfig::default());
        sim.action = PetAction::Walk;
        sim.facing = Facing::Left;
        sim.vx = -sim.config.walk_speed;
        sim.next_decision_at = 10.0;

        sim.step(0.05);
        assert_eq!(sim.facing, Facing::Right);
        assert!(sim.vx > 0.0);
    }

    #[test]
    fn docked_pet_patrols_perch_follows_window_and_falls_on_undock() {
        let area = WorkArea {
            left: 0.0,
            top: 0.0,
            width: 1920.0,
            height: 1040.0,
        };
        let mut sim = PetSimulation::new(BearKind::Yier, area, 500.0, PetConfig::default());
        let perch = PerchSurface {
            left: 300.0,
            right: 900.0,
            top_y: 260.0,
        };
        sim.dock_to_perch(perch);
        assert_eq!(sim.action, PetAction::LandBounce);
        assert!((sim.y - (260.0 - 180.0 + 12.0)).abs() < 0.01);

        // 宿主窗口向右下方平移时，桌宠保持相对水平位置平滑跟随
        let prev_x = sim.x;
        sim.update_perch(PerchSurface {
            left: 420.0,
            right: 1020.0,
            top_y: 310.0,
        });
        assert!((sim.x - (prev_x + 120.0)).abs() < 0.01);
        assert!((sim.y - (310.0 - 180.0 + 12.0)).abs() < 0.01);

        // 在宿主窗口顶边漫步到左边界时折返
        sim.action = PetAction::Walk;
        sim.x = sim.surface_bounds_x().0;
        sim.facing = Facing::Left;
        sim.vx = -sim.config.walk_speed;
        sim.next_decision_at = 10.0;
        sim.step(0.05);
        assert_eq!(sim.facing, Facing::Right);
        assert!(sim.vx > 0.0);

        // 宿主关闭/最小化脱附后自然进入自由落体回到任务栏
        sim.undock(true);
        assert!(sim.perch.is_none());
        assert_eq!(sim.action, PetAction::Fall);
    }
}
