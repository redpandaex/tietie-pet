//! 透明无边框置顶宠物浮窗 View（默认 180×180，支持 75%~150% 实时缩放，方案 A 核心实现）。
//!
//! - 60 FPS 异步循环推进 `PetSimulation` 状态机与 `FramePlayer` 帧动画；
//! - 左键按下位移 > 5px 进入自定义平滑拖拽（Win32 `GetCursorPos` + `SetWindowPos`，免受 Aero Snap 干扰），
//!   松手进入重力下落与 Q 弹着陆；
//! - 左键轻点触发摸头冒爱心（连戳 5 次鼓嘴生气）；
//! - 双熊靠近或拖拽到一起自动合并触发专属「贴贴抱抱」合体演出；
//! - 右键呼出伴生面板。

use std::time::{Duration, Instant};

use gpui::{
    Context, MouseButton, MouseDownEvent, ObjectFit, Window, div, img, prelude::*, px, rgb, rgba,
    size,
};
use tietie_assets::FramePlayer;
use tietie_core::{
    BearKind, DuoSceneKind, PetAction, PetConfig, PetSimulation, SnackKind, WorkArea, ambient_line,
};

use crate::platform::{self, NativeWindowHandle, PhysicalPoint};
use crate::sprites::SpriteCache;
use crate::state::{self, AppState, ProximityAction};

const TICK_INTERVAL: Duration = Duration::from_millis(16);
const DRAG_THRESHOLD_LOGICAL: f32 = 5.0;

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
    sim: PetSimulation,
    player: FramePlayer,
    pointer: PointerState,
    click_through: bool,
    paused_for_duo: bool,
    scale_factor: f32,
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
        work_area: WorkArea,
        initial_x: f32,
        config: PetConfig,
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
            sim,
            player: FramePlayer::new("idle"),
            pointer: PointerState::Idle,
            click_through,
            paused_for_duo: false,
            scale_factor,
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
        self.sim.action == PetAction::Sleep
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
        self.sim.x = target_x.clamp(
            work_area.left,
            (work_area.right() - self.sim.config.window_size).max(work_area.left),
        );
        self.sim.y = self.sim.floor_y();
        self.sim.vx = 0.0;
        self.sim.vy = 0.0;
        self.sim.trigger_happy_greet(bubble_text);
        if let Some(handle) = self.native_handle {
            let (_, scale) = platform::work_area_for_window(handle);
            self.scale_factor = scale;
            platform::move_window_logical(handle, self.sim.x, self.sim.y, scale, true);
            platform::set_window_visible(handle, true);
        }
        cx.notify();
    }

    pub fn set_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        let clamped = scale.clamp(0.75, 1.5);
        let new_size = (180.0 * clamped).round();
        let prev_center = self.sim.center_x();
        self.sim.set_window_size(new_size);
        let max_x = (self.sim.work_area.right() - new_size).max(self.sim.work_area.left);
        self.sim.x = (prev_center - new_size * 0.5).clamp(self.sim.work_area.left, max_x);
        if !matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            self.sim.y = self.sim.floor_y();
        }
        window.resize(size(px(new_size), px(new_size)));
        if let Some(handle) = self.native_handle {
            let (_, dpi_scale) = platform::work_area_for_window(handle);
            self.scale_factor = dpi_scale;
            platform::move_and_resize_window_logical(
                handle,
                self.sim.x,
                self.sim.y,
                new_size,
                new_size,
                dpi_scale,
                false,
            );
        }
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
        self.sim.x = target_x;
        self.sim.snap_to_floor();
        if let Some(handle) = self.native_handle {
            let (_, scale) = platform::work_area_for_window(handle);
            self.scale_factor = scale;
            platform::move_window_logical(handle, self.sim.x, self.sim.y, scale, true);
            platform::set_window_visible(handle, true);
        }
        cx.notify();
    }

    pub fn trigger_snack_reaction(&mut self, snack: SnackKind, cx: &mut Context<Self>) {
        self.sim.action = PetAction::Eat;
        self.sim.show_bubble(snack.reaction_line(self.kind), 2.8);
        self.player.set_clip("eat");
        cx.notify();
    }

    /// 响应伴生面板的「摸头互动」按钮（悬空拖拽或下落时不打断物理动作，仅弹气泡）。
    pub fn trigger_pat_reaction(&mut self, cx: &mut Context<Self>) {
        if matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            let line = match self.kind {
                BearKind::Yier => "落地再摸头呀~",
                BearKind::Bubu => "收到，先让我落地~",
            };
            self.sim.show_bubble(line, 2.0);
        } else {
            self.sim.on_pat();
        }
        cx.notify();
    }

    pub fn show_reminder_bubble(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let msg = text.into();
        if matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            self.sim.show_bubble(msg, 4.2);
        } else {
            self.sim.trigger_happy_greet(msg);
            self.sim.show_bubble(
                self.sim.bubble.clone().unwrap_or_default(),
                4.2,
            );
        }
        cx.notify();
    }

    pub fn on_duo_proximity_greet(&mut self, cx: &mut Context<Self>) {
        let line = match self.kind {
            BearKind::Yier => "布布贴贴♡",
            BearKind::Bubu => "贴贴抱抱~",
        };
        self.sim.trigger_happy_greet(line);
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
            self.sim.on_pat();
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
                    self.sim.on_pat();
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
                        self.sim.begin_drag();
                        self.sim
                            .update_drag(start_origin_x + dx, start_origin_y + dy, dt);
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
                    self.sim.end_drag();
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / self.scale_factor.max(0.5);
                    let dy = (cur.y - start_cursor.y) as f32 / self.scale_factor.max(0.5);
                    self.sim
                        .update_drag(start_origin_x + dx, start_origin_y + dy, dt);
                    moved_by_drag = true;
                }
            }
        }

        if pat_triggered {
            state::record_pat(cx);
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
            let can_greet = !moved_by_drag
                && !matches!(self.sim.action, PetAction::Drag | PetAction::Fall);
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
}

impl Render for PetOverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clip_key = self.sim.action.clip_key();
        let clip = self.sprites.clip(self.kind, clip_key);
        let frame_image = clip.frame(self.player.frame_index(), self.sim.facing);

        // 按当前浮窗尺寸等比缩放精灵并施加 60 FPS 连续弹性补间（脚底为锚点居中对齐）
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
    }
}
