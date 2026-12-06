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
            bubble: Some(match kind {
                BearKind::Yier => "一二来贴贴啦~".to_string(),
                BearKind::Bubu => "布布在岗陪伴中".to_string(),
            }),
            bubble_remaining: 3.5,
            state_elapsed: 0.0,
            motion_time: match kind {
                BearKind::Yier => 0.0,
                BearKind::Bubu => 1.1,
            },
            next_decision_at: 2.2,
            recent_pokes: 0,
            since_last_poke: 10.0,
            rng_state: seed,
        };
        sim.next_decision_at = 1.6 + sim.next_unit_f32() * 1.8;
        sim
    }

    pub fn floor_y(&self) -> f32 {
        Self::floor_y_for(self.work_area, self.config)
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
        let was_on_floor = (self.y - self.floor_y()).abs() <= 4.0;
        self.work_area = work_area;
        self.x = Self::clamp_x_for(self.x, self.work_area, self.config);
        if was_on_floor && !matches!(self.action, PetAction::Drag | PetAction::Fall) {
            self.y = self.floor_y();
        }
    }

    pub fn set_window_size(&mut self, window_size: f32) {
        self.config.window_size = window_size.clamp(120.0, 320.0);
        self.config.floor_overlap = (self.config.window_size * 0.068).round();
        self.x = Self::clamp_x_for(self.x, self.work_area, self.config);
        if !matches!(self.action, PetAction::Drag | PetAction::Fall) {
            self.y = self.floor_y();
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
        self.x = Self::clamp_x_for(self.x, self.work_area, self.config);
        self.y = self.floor_y();
        self.vx = 0.0;
        self.vy = 0.0;
        self.drag_sway_x = 0.0;
        self.set_action(PetAction::LandBounce);
        self.show_bubble("着陆成功！", 2.0);
    }

    pub fn begin_drag(&mut self) {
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

    /// 轻点摸头 / 连续戳互动。
    pub fn on_pat(&mut self) {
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
            let line = match self.kind {
                BearKind::Yier => "嘿嘿，摸头好舒服♡",
                BearKind::Bubu => "收到贴贴能量 ✓",
            };
            self.show_bubble(line, 2.2);
        }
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
                self.y = self.floor_y();
                if self.state_elapsed >= self.next_decision_at {
                    let roll = self.next_unit_f32();
                    if self.patrol_enabled && roll < 0.65 {
                        // 决定向左或向右漫步
                        let min_x = self.work_area.left + 40.0;
                        let max_x = (self.work_area.right() - self.config.window_size - 40.0)
                            .max(min_x);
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
                        self.next_decision_at = 2.4 + self.next_unit_f32() * 3.8;
                    } else if roll > 0.86 {
                        self.set_action(PetAction::Sleep);
                        self.next_decision_at = 5.0 + self.next_unit_f32() * 4.0;
                    } else {
                        self.state_elapsed = 0.0;
                        self.next_decision_at = 2.2 + self.next_unit_f32() * 2.8;
                    }
                }
            }
            PetAction::Walk => {
                if !self.patrol_enabled {
                    self.vx = 0.0;
                    self.set_action(PetAction::Idle);
                } else {
                    self.y = self.floor_y();
                    self.x += self.vx * dt;

                    let min_x = self.work_area.left;
                    let max_x = (self.work_area.right() - self.config.window_size).max(min_x);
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
}
