//! 透明无边框置顶宠物浮窗 View（常规 180×180；单熊键盘同步模式自动平滑切换为 238×248 键桌浮窗）。
//!
//! - 60 FPS 异步循环推进 `PetSimulation` 状态机与 `FramePlayer` 帧动画；
//! - 左键按下位移 > 5px 进入自定义平滑拖拽（Win32 `GetCursorPos` + `SetWindowPos`，免受 Aero Snap 干扰），
//!   松手进入重力下落与 Q 弹着陆（单熊键盘模式下松手直接留在目标位置方便任意摆放）；
//! - 左键轻点触发摸头冒爱心（连戳 5 次鼓嘴生气）；
//! - 开启「单熊键盘」后切换正面打字序列帧并在正下方渲染 60% 实体机械键盘，实时跟随真实按键与手速流汗；
//! - 右键呼出伴生面板。

use std::time::{Duration, Instant};

use gpui::{
    Context, MouseButton, MouseDownEvent, ObjectFit, Window, div, img, prelude::*, px, rgb, rgba,
    size,
};
use tietie_assets::FramePlayer;
use tietie_core::{
    BearKind, DuoSceneKind, Facing, PetAction, PetConfig, PetSimulation, SnackKind, TypingTier,
    WorkArea, ambient_line,
};

use crate::keyboard_ui::{KeyboardTheme, keyboard_metrics, render_mini_keyboard};
use crate::platform::{self, NativeWindowHandle, PhysicalPoint, RawKeyboardMonitor};
use crate::sprites::SpriteCache;
use crate::state::{self, AppState, ProximityAction};

const TICK_INTERVAL: Duration = Duration::from_millis(16);
const DRAG_THRESHOLD_LOGICAL: f32 = 5.0;
pub const SOLO_TYPING_BASE_W: f32 = 238.0;
const SOLO_TYPING_BASE_H: f32 = 248.0;

#[derive(Debug, Clone, Copy)]
enum PointerState {
    Idle,
    Pressed {
        start_cursor: PhysicalPoint,
        start_origin_x: f32,
        start_origin_y: f32,
    },
    Dragging {
        start_cursor: PhysicalPoint,
        start_origin_x: f32,
        start_origin_y: f32,
    },
}

pub struct PetOverlayView {
    kind: BearKind,
    native_handle: Option<NativeWindowHandle>,
    sprites: SpriteCache,
    raw_keyboard: RawKeyboardMonitor,
    sim: PetSimulation,
    player: FramePlayer,
    pointer: PointerState,
    click_through: bool,
    paused_for_duo: bool,
    typing_solo: bool,
    pet_scale: f32,
    scale_factor: f32,
    elapsed: f32,
    last_tick: Instant,
    work_area_sync_counter: u32,
    ambient_elapsed: f32,
    next_ambient_at: f32,
    ambient_seed: usize,
}

impl PetOverlayView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        kind: BearKind,
        native_handle: Option<NativeWindowHandle>,
        sprites: SpriteCache,
        raw_keyboard: RawKeyboardMonitor,
        work_area: WorkArea,
        initial_x: f32,
        config: PetConfig,
        pet_scale: f32,
        patrol_enabled: bool,
        click_through: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut sim = PetSimulation::new(kind, work_area, initial_x, config);
        sim.set_patrol_enabled(patrol_enabled);

        let scale_factor = native_handle
            .map(|h| platform::work_area_for_window(h).1)
            .unwrap_or(1.0);

        let view = Self {
            kind,
            native_handle,
            sprites,
            raw_keyboard,
            sim,
            player: FramePlayer::new("idle"),
            pointer: PointerState::Idle,
            click_through,
            paused_for_duo: false,
            typing_solo: false,
            pet_scale: pet_scale.clamp(0.75, 1.5),
            scale_factor,
            elapsed: 0.0,
            last_tick: Instant::now(),
            work_area_sync_counter: 0,
            ambient_elapsed: 0.0,
            next_ambient_at: match kind {
                BearKind::Yier => 24.0,
                BearKind::Bubu => 39.0,
            },
            ambient_seed: match kind {
                BearKind::Yier => 1,
                BearKind::Bubu => 2,
            },
        };

        // 60Hz 驱动物理模拟、自定义拖拽追踪与帧动画推进
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK_INTERVAL).await;
                let ok = this.update(cx, |view, cx| {
                    view.tick(cx);
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    pub fn native_handle(&self) -> Option<NativeWindowHandle> {
        self.native_handle
    }

    pub fn is_sleeping(&self) -> bool {
        !self.typing_solo && self.sim.action == PetAction::Sleep
    }

    pub fn set_click_through(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.click_through = enabled;
        if enabled {
            self.pointer = PointerState::Idle;
        }
        cx.notify();
    }

    pub fn set_patrol_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.sim.set_patrol_enabled(enabled);
        cx.notify();
    }

    pub fn set_paused_for_duo(&mut self, paused: bool, cx: &mut Context<Self>) {
        self.paused_for_duo = paused;
        if paused {
            self.pointer = PointerState::Idle;
            self.sim.vx = 0.0;
            self.sim.vy = 0.0;
            self.sim.action = PetAction::Idle;
        }
        self.last_tick = Instant::now();
        cx.notify();
    }

    /// 切换单熊独立键盘同步模式并同步调整窗口高度与贴底坐标。
    pub fn set_typing_solo(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.typing_solo == enabled {
            return;
        }
        let prev_w = self.current_window_w();
        let prev_center_x = self.sim.x + prev_w * 0.5;
        self.typing_solo = enabled;
        self.pointer = PointerState::Idle;
        self.sim.vx = 0.0;
        self.sim.vy = 0.0;
        self.sim.action = PetAction::Idle;

        self.apply_window_geometry(prev_center_x, window);
        if enabled {
            // 打字界面保持极简纯净，不弹出多余说明文字气泡
            self.sim.bubble = None;
        }
        cx.notify();
    }

    fn current_window_w(&self) -> f32 {
        if self.typing_solo {
            (SOLO_TYPING_BASE_W * self.pet_scale).round()
        } else {
            (180.0 * self.pet_scale).round()
        }
    }

    fn current_window_h(&self) -> f32 {
        if self.typing_solo {
            (SOLO_TYPING_BASE_H * self.pet_scale).round()
        } else {
            (180.0 * self.pet_scale).round()
        }
    }

    fn apply_window_geometry(&mut self, anchor_center_x: f32, window: &mut Window) {
        let win_w = self.current_window_w();
        let win_h = self.current_window_h();
        self.sim.set_window_size((180.0 * self.pet_scale).round());
        let max_x = (self.sim.work_area.right() - win_w).max(self.sim.work_area.left);
        self.sim.x = (anchor_center_x - win_w * 0.5).clamp(self.sim.work_area.left, max_x);
        if self.typing_solo {
            self.sim.y = self.sim.work_area.bottom() - win_h + (8.0 * self.pet_scale).round();
        } else if !matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            self.sim.y = self.sim.floor_y();
        }
        window.resize(size(px(win_w), px(win_h)));
        if let Some(handle) = self.native_handle {
            let (area, dpi_scale) = platform::work_area_for_window(handle);
            self.sim.set_work_area(area);
            self.scale_factor = dpi_scale;
            platform::move_and_resize_window_logical(
                handle,
                self.sim.x,
                self.sim.y,
                win_w,
                win_h,
                dpi_scale,
                false,
            );
        }
    }

    pub fn resume_from_duo(
        &mut self,
        work_area: WorkArea,
        target_x: f32,
        bubble_text: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.paused_for_duo = false;
        self.pointer = PointerState::Idle;
        self.last_tick = Instant::now();
        self.sim.set_work_area(work_area);
        let win_w = self.current_window_w();
        self.sim.x = target_x.clamp(
            work_area.left,
            (work_area.right() - win_w).max(work_area.left),
        );
        self.sim.y = if self.typing_solo {
            work_area.bottom() - self.current_window_h() + (8.0 * self.pet_scale).round()
        } else {
            self.sim.floor_y()
        };
        self.sim.vx = 0.0;
        self.sim.vy = 0.0;
        if self.typing_solo {
            self.sim.show_bubble(bubble_text, 2.2);
        } else {
            self.sim.trigger_happy_greet(bubble_text);
        }
        if let Some(handle) = self.native_handle {
            let (_, scale) = platform::work_area_for_window(handle);
            self.scale_factor = scale;
            platform::move_window_logical(handle, self.sim.x, self.sim.y, scale, true);
            platform::set_window_visible(handle, true);
        }
        cx.notify();
    }

    pub fn set_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        let prev_center = self.sim.x + self.current_window_w() * 0.5;
        self.pet_scale = scale.clamp(0.75, 1.5);
        self.apply_window_geometry(prev_center, window);
        cx.notify();
    }

    pub fn reset_to_floor(
        &mut self,
        work_area: WorkArea,
        target_x: f32,
        cx: &mut Context<Self>,
    ) {
        self.paused_for_duo = false;
        self.pointer = PointerState::Idle;
        self.sim.set_work_area(work_area);
        let win_w = self.current_window_w();
        self.sim.x = target_x.clamp(
            work_area.left,
            (work_area.right() - win_w).max(work_area.left),
        );
        if self.typing_solo {
            self.sim.y =
                work_area.bottom() - self.current_window_h() + (8.0 * self.pet_scale).round();
        } else {
            self.sim.snap_to_floor();
        }
        if let Some(handle) = self.native_handle {
            let (_, scale) = platform::work_area_for_window(handle);
            self.scale_factor = scale;
            platform::move_window_logical(handle, self.sim.x, self.sim.y, scale, true);
            platform::set_window_visible(handle, true);
        }
        cx.notify();
    }

    pub fn trigger_snack_reaction(&mut self, snack: SnackKind, cx: &mut Context<Self>) {
        if !self.typing_solo {
            self.sim.action = PetAction::Eat;
            self.player.set_clip("eat");
        }
        self.sim.show_bubble(snack.reaction_line(self.kind), 2.8);
        cx.notify();
    }

    /// 响应伴生面板的「摸头互动」按钮（悬空拖拽或打字模式时不打断当前键盘态，仅弹气泡）。
    pub fn trigger_pat_reaction(&mut self, cx: &mut Context<Self>) {
        if self.typing_solo || matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            let line = match self.kind {
                BearKind::Yier => "边打字边摸头好开心♡",
                BearKind::Bubu => "收到贴贴能量 ✓",
            };
            self.sim.show_bubble(line, 2.0);
        } else {
            self.sim.on_pat();
        }
        cx.notify();
    }

    pub fn show_reminder_bubble(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let msg = text.into();
        if self.typing_solo || matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            self.sim.show_bubble(msg, 4.2);
        } else {
            self.sim.trigger_happy_greet(msg);
            self.sim
                .show_bubble(self.sim.bubble.clone().unwrap_or_default(), 4.2);
        }
        cx.notify();
    }

    pub fn on_duo_proximity_greet(&mut self, cx: &mut Context<Self>) {
        let line = match self.kind {
            BearKind::Yier => "布布贴贴♡",
            BearKind::Bubu => "贴贴抱抱~",
        };
        if self.typing_solo {
            self.sim.show_bubble(line, 2.2);
        } else {
            self.sim.trigger_happy_greet(line);
        }
        cx.notify();
    }

    fn on_left_mouse_down(
        &mut self,
        _event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.click_through || self.paused_for_duo {
            return;
        }
        if let Some(cursor) = platform::cursor_pos_physical() {
            if let Some(handle) = self.native_handle {
                let (area, scale) = platform::work_area_for_window(handle);
                self.sim.set_work_area(area);
                self.scale_factor = scale;
            }
            self.pointer = PointerState::Pressed {
                start_cursor: cursor,
                start_origin_x: self.sim.x,
                start_origin_y: self.sim.y,
            };
        } else {
            if self.typing_solo {
                self.sim.show_bubble("敲字加油♡", 2.0);
            } else {
                self.sim.on_pat();
            }
            state::record_pat(cx);
            cx.notify();
        }
    }

    fn on_right_mouse_down(
        &mut self,
        _event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.click_through {
            return;
        }
        cx.defer(state::open_or_focus_companion);
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.paused_for_duo {
            self.last_tick = Instant::now();
            return;
        }

        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;
        self.elapsed += dt;

        // 定期刷新显示器工作区（应对任务栏自动隐藏/分辨率变更/多屏拖拽）
        self.work_area_sync_counter = self.work_area_sync_counter.wrapping_add(1);
        if self.work_area_sync_counter.is_multiple_of(45)
            && let Some(handle) = self.native_handle
        {
            let (area, scale) = platform::work_area_for_window(handle);
            self.scale_factor = scale;
            self.sim.set_work_area(area);
        }

        let mut moved_by_drag = false;
        let mut pat_triggered = false;

        match self.pointer {
            PointerState::Idle => {}
            PointerState::Pressed {
                start_cursor,
                start_origin_x,
                start_origin_y,
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    if self.typing_solo {
                        let line = match self.kind {
                            BearKind::Yier => "打字能量 +1 ♡",
                            BearKind::Bubu => "继续保持节奏 ✓",
                        };
                        self.sim.show_bubble(line, 2.0);
                    } else {
                        self.sim.on_pat();
                    }
                    pat_triggered = true;
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / self.scale_factor.max(0.5);
                    let dy = (cur.y - start_cursor.y) as f32 / self.scale_factor.max(0.5);
                    if (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD_LOGICAL {
                        self.pointer = PointerState::Dragging {
                            start_cursor,
                            start_origin_x,
                            start_origin_y,
                        };
                        if self.typing_solo {
                            self.sim.x = start_origin_x + dx;
                            self.sim.y = start_origin_y + dy;
                        } else {
                            self.sim.begin_drag();
                            self.sim
                                .update_drag(start_origin_x + dx, start_origin_y + dy, dt);
                        }
                        moved_by_drag = true;
                    }
                }
            }
            PointerState::Dragging {
                start_cursor,
                start_origin_x,
                start_origin_y,
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    if let Some(handle) = self.native_handle {
                        let (area, scale) = platform::work_area_for_window(handle);
                        self.scale_factor = scale;
                        self.sim.set_work_area(area);
                    }
                    if !self.typing_solo {
                        self.sim.end_drag();
                    }
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / self.scale_factor.max(0.5);
                    let dy = (cur.y - start_cursor.y) as f32 / self.scale_factor.max(0.5);
                    if self.typing_solo {
                        self.sim.x = start_origin_x + dx;
                        self.sim.y = start_origin_y + dy;
                    } else {
                        self.sim
                            .update_drag(start_origin_x + dx, start_origin_y + dy, dt);
                    }
                    moved_by_drag = true;
                }
            }
        }

        if pat_triggered {
            state::record_pat(cx);
        }

        // 单熊键盘模式：跳过常规漫步/重力/合体逻辑，仅推进气泡倒计时与拖拽坐标更新
        if self.typing_solo {
            if moved_by_drag && let Some(handle) = self.native_handle {
                platform::move_window_logical(
                    handle,
                    self.sim.x,
                    self.sim.y,
                    self.scale_factor,
                    false,
                );
            }
            // 仅消耗气泡倒计时，不走常规漫步/下落
            if self.sim.bubble.is_some() {
                let saved_x = self.sim.x;
                let saved_y = self.sim.y;
                let was_patrol = self.sim.patrol_enabled;
                self.sim.patrol_enabled = false;
                self.sim.action = PetAction::Idle;
                let _ = self.sim.step(dt);
                self.sim.patrol_enabled = was_patrol;
                self.sim.x = saved_x;
                self.sim.y = saved_y;
            }
            cx.notify();
            return;
        }

        let outcome = self.sim.step(dt);

        // 待机时按主导性格偶尔冒出暖心本地气泡
        if self.sim.action == PetAction::Idle && self.sim.bubble.is_none() {
            self.ambient_elapsed += dt;
            if self.ambient_elapsed >= self.next_ambient_at {
                self.ambient_elapsed = 0.0;
                self.ambient_seed = self.ambient_seed.wrapping_add(1);
                self.next_ambient_at = 36.0 + ((self.ambient_seed * 7) % 21) as f32;
                let (muted, personality, mood) = {
                    let app = cx.global::<AppState>();
                    (
                        app.save.preferences.muted,
                        app.save.growth.personality.dominant(),
                        app.save.growth.stats.mood,
                    )
                };
                if !muted {
                    let line = ambient_line(self.kind, personality, mood, self.ambient_seed);
                    self.sim.show_bubble(line, 3.4);
                }
            }
        } else {
            self.ambient_elapsed = 0.0;
        }

        if moved_by_drag || outcome.window_moved || outcome.action_changed {
            if (moved_by_drag || outcome.window_moved)
                && let Some(handle) = self.native_handle
            {
                platform::move_window_logical(
                    handle,
                    self.sim.x,
                    self.sim.y,
                    self.scale_factor,
                    false,
                );
            }
            let floor_dist = (self.sim.floor_y() - self.sim.y).abs();
            let can_greet =
                !moved_by_drag && !matches!(self.sim.action, PetAction::Drag | PetAction::Fall);
            match state::report_overlay_position(
                self.kind,
                self.sim.center_x(),
                floor_dist,
                can_greet,
                cx,
            ) {
                ProximityAction::None => {}
                ProximityAction::Greet => {
                    self.on_duo_proximity_greet(cx);
                }
                ProximityAction::MergeHug(mid_x) => {
                    cx.defer(move |cx| {
                        state::start_duo_scene(DuoSceneKind::Hug, Some(mid_x), true, cx);
                    });
                }
            }
        }

        let clip_key = self.sim.action.clip_key();
        let _clip_switched = self.player.set_clip(clip_key);
        let clip = self.sprites.clip(self.kind, clip_key);
        let _frame_advanced = self.player.advance(dt, clip.fps, clip.len(), clip.looping);

        cx.notify();
    }

    fn render_solo_typing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.raw_keyboard.snapshot();
        let clip = self.sprites.clip(self.kind, snap.solo_clip);
        // 正面 Bongo Cat 趴键盘图严格保持原始正面朝向，确保画面左右爪与键盘左右半区 1:1 对应
        let frame_image = clip.frame(snap.solo_frame, Facing::Right);

        let win_w = self.current_window_w();
        let kb_w = (218.0 * self.pet_scale).round();
        let kb_m = keyboard_metrics(kb_w);
        let shadow_pad_b = (12.0 * self.pet_scale).round();

        let sprite_size = (150.0 * self.pet_scale).round();
        // 256×256 帧中平直胸口截断线锁死在 y=236（距画布底边 20/256），精确贴合到奶白键盘上沿内 2px
        let torso_from_bottom = sprite_size * (20.0 / 256.0);
        let press_down = snap.solo_pulse * 1.9 * self.pet_scale;
        let breath = match snap.tier {
            TypingTier::Idle => (self.elapsed * 2.3).sin() * 1.0 * self.pet_scale,
            TypingTier::Sweat => (self.elapsed * 3.1).sin() * 0.55 * self.pet_scale,
            _ => 0.0,
        };
        let sprite_bottom = (shadow_pad_b + kb_m.total_height
            - 2.0 * self.pet_scale
            - torso_from_bottom
            - press_down
            + breath)
            .max(0.0);

        let theme = match self.kind {
            BearKind::Yier => KeyboardTheme::Yier,
            BearKind::Bubu => KeyboardTheme::Bubu,
        };
        let opacity = if self.click_through { 0.74 } else { 1.0 };

        let overlay_id = match self.kind {
            BearKind::Yier => "pet-overlay-yier",
            BearKind::Bubu => "pet-overlay-bubu",
        };

        div()
            .id(overlay_id)
            .size_full()
            .relative()
            .cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_left_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            // 下层：现代奶白 3D 迷你机械键盘（清晰单字符刻字 + 角色专属柔光余晖与涟漪星尘）
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(shadow_pad_b))
                    .opacity(opacity)
                    .flex()
                    .justify_center()
                    .child(render_mini_keyboard(&snap, kb_w, true, theme)),
            )
            // 上层：Bongo Cat 趴键盘小熊（平直胸口紧贴键盘上沿，拍键小爪自然跨在键盘顶缘）
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(sprite_bottom))
                    .opacity(opacity)
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .size(px(sprite_size))
                            .child(img(frame_image).size_full().object_fit(ObjectFit::Contain)),
                    ),
            )
            .when_some(self.sim.bubble.clone(), |root, text| {
                root.child(
                    div()
                        .absolute()
                        .top(px(4.0))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .max_w(px((win_w - 14.0).max(128.0)))
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded_full()
                                .bg(rgb(0xFFFBF6))
                                .border_1()
                                .border_color(rgb(0xE8D4C4))
                                .shadow_sm()
                                .font_family("Microsoft YaHei UI")
                                .text_size(px(11.0))
                                .line_height(px(14.5))
                                .text_color(rgb(0x5C4338))
                                .child(text),
                        ),
                )
            })
            .when(self.click_through, |root| {
                root.child(
                    div()
                        .absolute()
                        .bottom(px(6.0))
                        .right(px(6.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(rgba(0x3C2922CC))
                        .font_family("Microsoft YaHei UI")
                        .text_size(px(10.5))
                        .line_height(px(13.0))
                        .text_color(rgb(0xFFFAF3))
                        .child("穿透"),
                )
            })
    }
}

impl Render for PetOverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.typing_solo {
            return self.render_solo_typing(cx).into_any_element();
        }

        let clip_key = self.sim.action.clip_key();
        let clip = self.sprites.clip(self.kind, clip_key);
        let frame_image = clip.frame(self.player.frame_index(), self.sim.facing);

        let win_size = self.sim.config.window_size;
        let base_sprite = win_size * 0.822;
        let min_sprite = base_sprite * 0.76;
        let max_sprite = base_sprite * 1.20;
        let sprite_w = (base_sprite * self.sim.render_scale_x).clamp(min_sprite, max_sprite);
        let sprite_h = (base_sprite * self.sim.render_scale_y).clamp(min_sprite, max_sprite);
        let sway_margin = self.sim.drag_sway_x;
        let bottom_lift = 2.0 + self.sim.bob_y;

        let sprite_opacity = if self.click_through { 0.72 } else { 1.0 };

        let (paper_bg, paper_border, tail_left) = match self.kind {
            BearKind::Yier => (0xFFF5E9, 0xD5AF96, true),
            BearKind::Bubu => (0xF4E6D6, 0xCBAE93, false),
        };

        let bubble_max_w = (win_size - 16.0).max(128.0);
        let bubble_el = self.sim.bubble.as_ref().map(|text| {
            let mut card = div()
                .max_w(px(bubble_max_w))
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(12.0))
                .bg(rgb(paper_bg))
                .border_1()
                .border_color(rgb(paper_border))
                .font_family("Microsoft YaHei UI")
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(rgb(0x3C2922))
                .line_clamp(2)
                .shadow_sm()
                .child(text.clone());

            card = if tail_left {
                card.rounded_bl(px(6.0))
            } else {
                card.rounded_br(px(6.0))
            };

            let tail_dots = if tail_left {
                div()
                    .w_full()
                    .pl(px(14.0))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(2.0))
                    .child(
                        div()
                            .size(px(7.0))
                            .rounded_full()
                            .bg(rgb(paper_bg))
                            .border_1()
                            .border_color(rgb(paper_border)),
                    )
                    .child(
                        div()
                            .ml(px(5.0))
                            .size(px(4.0))
                            .rounded_full()
                            .bg(rgb(paper_bg))
                            .border_1()
                            .border_color(rgb(paper_border)),
                    )
            } else {
                div()
                    .w_full()
                    .pr(px(14.0))
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(2.0))
                    .child(
                        div()
                            .size(px(7.0))
                            .rounded_full()
                            .bg(rgb(paper_bg))
                            .border_1()
                            .border_color(rgb(paper_border)),
                    )
                    .child(
                        div()
                            .mr(px(5.0))
                            .size(px(4.0))
                            .rounded_full()
                            .bg(rgb(paper_bg))
                            .border_1()
                            .border_color(rgb(paper_border)),
                    )
            };

            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .child(card)
                .child(tail_dots)
        });

        let overlay_id = match self.kind {
            BearKind::Yier => "pet-overlay-yier",
            BearKind::Bubu => "pet-overlay-bubu",
        };

        div()
            .id(overlay_id)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_left_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .child(
                div()
                    .w(px(sprite_w))
                    .h(px(sprite_h))
                    .mb(px(bottom_lift))
                    .ml(px(sway_margin))
                    .opacity(sprite_opacity)
                    .flex()
                    .items_end()
                    .justify_center()
                    .child(img(frame_image).size_full().object_fit(ObjectFit::Contain)),
            )
            .when_some(bubble_el, |root, bubble| {
                root.child(
                    div()
                        .absolute()
                        .top(px(5.0))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(bubble),
                )
            })
            .when(self.click_through, |root| {
                root.child(
                    div()
                        .absolute()
                        .bottom(px(6.0))
                        .right(px(6.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(rgba(0x3C2922CC))
                        .font_family("Microsoft YaHei UI")
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .text_color(rgb(0xFFFAF3))
                        .child("穿透"),
                )
            })
            .into_any_element()
    }
}
