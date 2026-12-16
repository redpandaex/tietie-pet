//! 双熊共用键盘浮窗（一二左半区 + 布布右半区 + 现代奶白 3D 60% 实体机械键盘）。
//!
//! - 一二与布布并排采用 Bongo Cat 趴键盘构图，平直胸口紧贴键盘上沿，两只熊独立响应左右半区与空格同步拍键；
//! - 60 FPS 驱动 3D 键帽下沉行程、320ms 平滑背光余晖（一二草莓粉光 / 布布蜂蜜杏光）与键心微光涟漪/星尘粒子；
//! - 连续输入满 35s 切克制专注眉眼、满 60s 轻挂 1 滴透亮淡蓝小汗珠、停手自动播温柔弯眼缓气休息帧，全程零冗余说明文字；
//! - 支持左键拖动自由摆放桌面位置、左键轻点双熊摸头、右键呼出伴生面板、实时缩放与防打扰穿透。

use std::time::{Duration, Instant};

use gpui_kit::{
    Context, ExternalPaths, FontWeight, MouseButton, MouseDownEvent, ObjectFit, ScrollEvent,
    Window, div, img, prelude::*, px, rgb, rgba, size,
};
use tietie_core::{AppCategory, BearKind, Facing, TypingTier, WorkArea};

use crate::keyboard_ui::{KeyboardCache, KeyboardTheme, desk_snack, keyboard_metrics};
use crate::platform::{
    self, DockedWindowStatus, DockedWindowTarget, NativeWindowHandle, PhysicalPoint,
    RawKeyboardMonitor,
};
use crate::play;
use crate::pocket;
use crate::sprites::SpriteCache;
use crate::state::{self, AppState};

const TICK_INTERVAL: Duration = Duration::from_millis(16);
const CALM_TICK_INTERVAL: Duration = Duration::from_millis(33);
const OCCLUDED_TICK_INTERVAL: Duration = Duration::from_millis(160);
const DRAG_THRESHOLD_LOGICAL: f32 = 5.0;
const DOCK_SNAP_ABOVE_DIP: f32 = 52.0;
const DOCK_SNAP_BELOW_DIP: f32 = 64.0;
pub const DUO_TYPING_BASE_W: f32 = 332.0;
pub const DUO_TYPING_BASE_H: f32 = 272.0;

#[derive(Debug, Clone, Copy)]
enum PointerState {
    Idle,
    Pressed {
        start_cursor: PhysicalPoint,
        start_x: f32,
        start_y: f32,
        start_dpi: f32,
    },
    Dragging {
        start_cursor: PhysicalPoint,
        start_x: f32,
        start_y: f32,
        start_dpi: f32,
    },
}

pub struct DuoTypingOverlayView {
    native_handle: Option<NativeWindowHandle>,
    sprites: SpriteCache,
    raw_keyboard: RawKeyboardMonitor,
    keyboard: KeyboardCache,
    work_area: WorkArea,
    x: f32,
    y: f32,
    scale: f32,
    dpi_scale: f32,
    click_through: bool,
    woke_from_nap: bool,
    last_typing_presses: u64,
    coding_paper_notified: bool,
    pointer: PointerState,
    docked_host: Option<DockedWindowTarget>,
    dock_offset_x: f32,
    hidden_by_dock_occlusion: bool,
    dock_poll_counter: u32,
    bubble: Option<String>,
    bubble_remaining: f32,
    elapsed: f32,
    last_tick: Instant,
}

impl DuoTypingOverlayView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        native_handle: Option<NativeWindowHandle>,
        sprites: SpriteCache,
        raw_keyboard: RawKeyboardMonitor,
        work_area: WorkArea,
        x: f32,
        y: f32,
        scale: f32,
        click_through: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let dpi_scale = native_handle
            .map(|h| platform::work_area_for_window(h).1)
            .unwrap_or(1.0);

        let view = Self {
            native_handle,
            sprites,
            raw_keyboard,
            keyboard: KeyboardCache::default(),
            work_area,
            x,
            y,
            scale: scale.clamp(0.75, 1.5),
            dpi_scale,
            click_through,
            woke_from_nap: false,
            last_typing_presses: 0,
            coding_paper_notified: false,
            pointer: PointerState::Idle,
            docked_host: None,
            dock_offset_x: 0.0,
            hidden_by_dock_occlusion: false,
            dock_poll_counter: 0,
            bubble: None,
            bubble_remaining: 0.0,
            elapsed: 0.0,
            last_tick: Instant::now(),
        };

        cx.spawn(async move |this, cx| {
            let mut interval = TICK_INTERVAL;
            loop {
                cx.background_executor().timer(interval).await;
                let res = this.update(cx, |view, cx| view.tick(cx));
                match res {
                    Ok(next) => {
                        interval = next;
                    }
                    Err(_) => break,
                }
            }
        })
        .detach();

        view
    }

    pub fn native_handle(&self) -> Option<NativeWindowHandle> {
        self.native_handle
    }

    pub fn set_click_through(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.click_through = enabled;
        if enabled {
            self.pointer = PointerState::Idle;
        }
        cx.notify();
    }

    pub fn show_bubble(&mut self, text: impl Into<String>, secs: f32, cx: &mut Context<Self>) {
        self.bubble = Some(text.into());
        self.bubble_remaining = secs;
        cx.notify();
    }

    pub fn set_sprites(&mut self, sprites: SpriteCache, cx: &mut Context<Self>) {
        self.sprites = sprites;
        cx.notify();
    }

    fn dock_bounds_x(host_left: f32, host_right: f32, win_w: f32) -> (f32, f32) {
        let min_x = host_left - win_w * 0.08;
        let max_x = host_right - win_w * 0.92;
        if max_x >= min_x {
            (min_x, max_x)
        } else {
            let centered = (host_left + host_right - win_w) * 0.5;
            (centered, centered)
        }
    }

    fn effective_dock_top_y(&self, host_top: f32, work_area: WorkArea) -> f32 {
        let h = (DUO_TYPING_BASE_H * self.scale).round();
        let shadow_pad_b = (14.0 * self.scale).round();
        let top_transparent = 18.0 * self.scale;
        let min_top = work_area.top + h - shadow_pad_b - top_transparent;
        host_top.max(min_top)
    }

    fn clear_dock(&mut self, clamp_into_work_area: bool) {
        self.docked_host = None;
        if self.hidden_by_dock_occlusion {
            self.hidden_by_dock_occlusion = false;
            if let Some(handle) = self.native_handle {
                platform::set_window_visible(handle, true);
            }
        }
        if clamp_into_work_area {
            let w = (DUO_TYPING_BASE_W * self.scale).round();
            let h = (DUO_TYPING_BASE_H * self.scale).round();
            let min_x = self.work_area.left;
            let max_x = (self.work_area.right() - w).max(min_x);
            let min_y = self.work_area.top;
            let max_y = (self.work_area.bottom() - h + (8.0 * self.scale).round()).max(min_y);
            self.x = self.x.clamp(min_x, max_x);
            self.y = self.y.clamp(min_y, max_y);
            if let Some(handle) = self.native_handle {
                platform::move_window_logical(handle, self.x, self.y, self.dpi_scale, false);
            }
        }
    }

    fn try_dock_after_drag(
        &mut self,
        origin_dpi: f32,
        release_cursor: Option<PhysicalPoint>,
    ) -> bool {
        let w = (DUO_TYPING_BASE_W * self.scale).round();
        let h = (DUO_TYPING_BASE_H * self.scale).round();
        let shadow_pad_b = (14.0 * self.scale).round();
        let actual_dpi = self
            .native_handle
            .map(|handle| platform::work_area_for_window(handle).1)
            .unwrap_or(origin_dpi)
            .max(0.5);
        let origin_phys_x = (self.x * origin_dpi).round() as i32;
        let origin_phys_y = (self.y * origin_dpi).round() as i32;
        let foot_x_phys = origin_phys_x + (w * 0.5 * actual_dpi).round() as i32;
        let foot_y_phys = origin_phys_y + ((h - shadow_pad_b) * actual_dpi).round() as i32;
        let (cursor_x_phys, cursor_y_phys) = release_cursor
            .map(|pt| (pt.x, pt.y))
            .unwrap_or((foot_x_phys, foot_y_phys));

        let Some(target) = platform::find_dock_target_physical(
            foot_x_phys,
            foot_y_phys,
            cursor_x_phys,
            cursor_y_phys,
            DOCK_SNAP_ABOVE_DIP,
            DOCK_SNAP_BELOW_DIP,
        ) else {
            return false;
        };

        let s = target.dpi_scale.max(0.5);
        self.dpi_scale = s;
        self.work_area = target.work_area;
        let host_left = target.rect.left as f32 / s;
        let host_right = target.rect.right as f32 / s;
        let host_top = self.effective_dock_top_y(target.rect.top as f32 / s, target.work_area);
        let foot_x_log = foot_x_phys as f32 / s;

        let (min_x, max_x) = Self::dock_bounds_x(host_left, host_right, w);
        self.x = (foot_x_log - w * 0.5).clamp(min_x, max_x);
        self.y = host_top - h + shadow_pad_b + 1.0;
        self.dock_offset_x = self.x - host_left;
        self.docked_host = Some(target);
        self.hidden_by_dock_occlusion = false;
        self.dock_poll_counter = 0;

        if let Some(handle) = self.native_handle {
            platform::move_window_logical(handle, self.x, self.y, s, true);
        }
        true
    }

    fn poll_docked_host(&mut self) {
        let Some(mut target) = self.docked_host else {
            return;
        };
        self.dock_poll_counter = self.dock_poll_counter.wrapping_add(1);
        let stride = if self.hidden_by_dock_occlusion { 1 } else { 2 };
        if !self.dock_poll_counter.is_multiple_of(stride) {
            return;
        }

        let w = (DUO_TYPING_BASE_W * self.scale).round();
        let h = (DUO_TYPING_BASE_H * self.scale).round();
        let shadow_pad_b = (14.0 * self.scale).round();
        let sample_x_phys = ((self.x + w * 0.5) * self.dpi_scale.max(0.5)).round() as i32;

        match platform::poll_docked_window(target, sample_x_phys) {
            DockedWindowStatus::Visible {
                rect,
                work_area,
                dpi_scale,
            } => {
                let s = dpi_scale.max(0.5);
                target.rect = rect;
                target.work_area = work_area;
                target.dpi_scale = s;
                self.docked_host = Some(target);
                self.work_area = work_area;
                self.dpi_scale = s;

                let host_left = rect.left as f32 / s;
                let host_right = rect.right as f32 / s;
                let host_top = self.effective_dock_top_y(rect.top as f32 / s, work_area);
                let (min_x, max_x) = Self::dock_bounds_x(host_left, host_right, w);

                let prev_x = self.x;
                let prev_y = self.y;
                self.x = (host_left + self.dock_offset_x).clamp(min_x, max_x);
                self.y = host_top - h + shadow_pad_b + 1.0;

                let moved = (self.x - prev_x).abs() >= 0.25 || (self.y - prev_y).abs() >= 0.25;
                let restored = self.hidden_by_dock_occlusion;
                if restored {
                    self.hidden_by_dock_occlusion = false;
                }
                if (moved || restored)
                    && let Some(handle) = self.native_handle
                {
                    platform::move_window_logical(handle, self.x, self.y, s, restored);
                    if restored {
                        platform::set_window_visible(handle, true);
                    }
                }
            }
            DockedWindowStatus::Occluded => {
                if !self.hidden_by_dock_occlusion {
                    self.hidden_by_dock_occlusion = true;
                    if let Some(handle) = self.native_handle {
                        platform::set_window_visible(handle, false);
                    }
                }
            }
            DockedWindowStatus::Detached => {
                self.clear_dock(true);
            }
        }
    }

    pub fn set_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        let prev_w = DUO_TYPING_BASE_W * self.scale;
        let prev_center_x = self.x + prev_w * 0.5;
        self.scale = scale.clamp(0.75, 1.5);
        let new_w = (DUO_TYPING_BASE_W * self.scale).round();
        let new_h = (DUO_TYPING_BASE_H * self.scale).round();

        if let Some(target) = self.docked_host {
            let s = target.dpi_scale.max(0.5);
            let host_left = target.rect.left as f32 / s;
            let host_right = target.rect.right as f32 / s;
            let host_top = self.effective_dock_top_y(target.rect.top as f32 / s, target.work_area);
            let shadow_pad_b = (14.0 * self.scale).round();
            let (min_x, max_x) = Self::dock_bounds_x(host_left, host_right, new_w);
            self.x = (prev_center_x - new_w * 0.5).clamp(min_x, max_x);
            self.y = host_top - new_h + shadow_pad_b + 1.0;
            self.dock_offset_x = self.x - host_left;
        } else {
            let max_x = (self.work_area.right() - new_w).max(self.work_area.left);
            self.x = (prev_center_x - new_w * 0.5).clamp(self.work_area.left, max_x);
            self.y = self.work_area.bottom() - new_h + (8.0 * self.scale).round();
        }

        window.resize(size(px(new_w), px(new_h)));
        if let Some(handle) = self.native_handle {
            let dpi = if let Some(target) = self.docked_host {
                target.dpi_scale.max(0.5)
            } else {
                let (area, d) = platform::work_area_for_window(handle);
                self.work_area = area;
                d
            };
            self.dpi_scale = dpi;
            platform::move_and_resize_window_logical(
                handle,
                self.x,
                self.y,
                new_w,
                new_h,
                dpi,
                false,
            );
        }
        cx.notify();
    }

    pub fn reset_to_floor(&mut self, work_area: WorkArea, cx: &mut Context<Self>) {
        self.clear_dock(false);
        self.work_area = work_area;
        let w = (DUO_TYPING_BASE_W * self.scale).round();
        let h = (DUO_TYPING_BASE_H * self.scale).round();
        self.x = (work_area.right() - w - 20.0).max(work_area.left + 16.0);
        self.y = work_area.bottom() - h + (8.0 * self.scale).round();
        if let Some(handle) = self.native_handle {
            let (_, dpi) = platform::work_area_for_window(handle);
            self.dpi_scale = dpi;
            platform::move_window_logical(handle, self.x, self.y, dpi, true);
            platform::set_window_visible(handle, true);
        }
        cx.notify();
    }

    fn on_left_mouse_down(
        &mut self,
        _event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.click_through {
            return;
        }
        self.woke_from_nap = cx.global_mut::<AppState>().play.breaks.wake_up();
        if let Some(cursor) = platform::cursor_pos_physical() {
            if let Some(handle) = self.native_handle {
                let (area, dpi) = platform::work_area_for_window(handle);
                self.work_area = area;
                self.dpi_scale = dpi;
            }
            self.pointer = PointerState::Pressed {
                start_cursor: cursor,
                start_x: self.x,
                start_y: self.y,
                start_dpi: self.dpi_scale.max(0.5),
            };
        } else {
            if std::mem::take(&mut self.woke_from_nap) {
                self.bubble = Some("唔……一二布布都醒啦~".to_string());
                self.bubble_remaining = 2.0;
            }
            cx.defer(state::record_pat);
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
        cx.defer(state::open_quick_menu_at_cursor);
    }

    fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.click_through || !event.modifiers.control {
            return;
        }
        let dy: f32 = event.delta.pixel_delta(px(20.0)).y.into();
        if dy.abs() < 0.5 {
            return;
        }
        let step = if dy > 0.0 { 1 } else { -1 };
        cx.defer(move |cx| state::step_pet_scale(step, cx));
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> Duration {
        play::check_return(cx);
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;
        self.elapsed += dt;
        if self.elapsed > 3600.0 {
            self.elapsed %= std::f32::consts::TAU * 100.0;
        }

        if self.bubble_remaining > 0.0 {
            self.bubble_remaining -= dt;
            if self.bubble_remaining <= 0.0 {
                self.bubble = None;
            }
        }

        match self.pointer {
            PointerState::Idle => {}
            PointerState::Pressed {
                start_cursor,
                start_x,
                start_y,
                start_dpi,
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    let line = if std::mem::take(&mut self.woke_from_nap) {
                        "唔……一二布布都醒啦~"
                    } else {
                        "一起贴贴码字~"
                    };
                    self.bubble = Some(line.to_string());
                    self.bubble_remaining = 1.8;
                    cx.defer(state::record_pat);
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / start_dpi;
                    let dy = (cur.y - start_cursor.y) as f32 / start_dpi;
                    if (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD_LOGICAL {
                        self.woke_from_nap = false;
                        self.clear_dock(false);
                        self.dpi_scale = start_dpi;
                        self.pointer = PointerState::Dragging {
                            start_cursor,
                            start_x,
                            start_y,
                            start_dpi,
                        };
                        self.x = start_x + dx;
                        self.y = start_y + dy;
                        if let Some(handle) = self.native_handle {
                            platform::move_window_logical(
                                handle,
                                self.x,
                                self.y,
                                start_dpi,
                                false,
                            );
                        }
                    }
                }
            }
            PointerState::Dragging {
                start_cursor,
                start_x,
                start_y,
                start_dpi,
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    let release_cursor = platform::cursor_pos_physical();
                    if let Some(cur) = release_cursor {
                        let dx = (cur.x - start_cursor.x) as f32 / start_dpi;
                        let dy = (cur.y - start_cursor.y) as f32 / start_dpi;
                        self.x = start_x + dx;
                        self.y = start_y + dy;
                    }
                    self.dpi_scale = start_dpi;
                    if !self.try_dock_after_drag(start_dpi, release_cursor)
                        && let Some(handle) = self.native_handle
                    {
                        let (area, dpi) = platform::work_area_for_window(handle);
                        if (dpi - start_dpi).abs() > 0.01 {
                            let ratio = start_dpi / dpi.max(0.5);
                            self.x *= ratio;
                            self.y *= ratio;
                        }
                        self.work_area = area;
                        self.dpi_scale = dpi;
                    }
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / start_dpi;
                    let dy = (cur.y - start_cursor.y) as f32 / start_dpi;
                    self.dpi_scale = start_dpi;
                    self.x = start_x + dx;
                    self.y = start_y + dy;
                    if let Some(handle) = self.native_handle {
                        platform::move_window_logical(
                            handle,
                            self.x,
                            self.y,
                            start_dpi,
                            false,
                        );
                    }
                }
            }
        }

        if matches!(self.pointer, PointerState::Idle) && self.docked_host.is_some() {
            self.poll_docked_host();
        }

        if self.hidden_by_dock_occlusion {
            return OCCLUDED_TICK_INTERVAL;
        }

        let facing = cx.global::<AppState>().save.preferences.keyboard_facing;
        let snap = self.raw_keyboard.snapshot(facing);
        let typed_now = snap.total_presses != self.last_typing_presses;
        self.last_typing_presses = snap.total_presses;
        if typed_now && cx.global::<AppState>().play.breaks.is_napping(now) {
            cx.global_mut::<AppState>().play.breaks.wake_up();
        }
        if snap.paper_elapsed.is_some() {
            if !self.coding_paper_notified {
                self.coding_paper_notified = true;
                let is_coding = {
                    let app = cx.global::<AppState>();
                    app.save.preferences.env_awareness_enabled
                        && !app.save.preferences.muted
                        && app.music_env.env_snapshot().foreground_category == AppCategory::Coding
                };
                if is_coding {
                    self.bubble = Some("写不动先喝口防脱发奶茶，顺便 git commit 一下~".to_string());
                    self.bubble_remaining = 3.4;
                }
            }
        } else {
            self.coding_paper_notified = false;
        }
        let (music_active, shred_active) = {
            let app = cx.global::<AppState>();
            (
                app.save.preferences.music_groove_enabled && app.music_env.music_snapshot().active,
                app.pocket.shred_paper_elapsed(BearKind::Yier).is_some()
                    || app.pocket.shred_paper_elapsed(BearKind::Bubu).is_some(),
            )
        };
        let active = !matches!(self.pointer, PointerState::Idle)
            || snap.tier != TypingTier::Idle
            || !snap.key_glow.is_empty()
            || !snap.ripples.is_empty()
            || snap.space_heart_progress.is_some()
            || snap.paper_elapsed.is_some()
            || music_active
            || shred_active
            || cx.global::<AppState>().play.breaks.scene(now).is_some()
            || cx.global::<AppState>().desk_snack.is_some();

        cx.notify();
        if active {
            TICK_INTERVAL
        } else {
            CALM_TICK_INTERVAL
        }
    }
}

/// 空格碰爪时先弹出，再缓缓上浮淡出。进度来自按下事件，与渲染帧率无关。
fn heart_motion(progress: f32) -> (f32, f32, f32) {
    let t = progress.clamp(0.0, 1.0);
    let lift = 26.0 * (1.0 - (1.0 - t).powi(3));
    let scale = if t < 0.25 {
        0.55 + 0.57 * (1.0 - (1.0 - 4.0 * t).powi(2))
    } else {
        1.12 - 0.22 * (t - 0.25) / 0.75
    };
    let opacity = (t * 8.0).min(1.0).min((1.0 - t) / 0.375);
    (lift, scale, opacity)
}

impl Render for DuoTypingOverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let facing = cx.global::<AppState>().save.preferences.keyboard_facing;
        let snap = self.raw_keyboard.snapshot(facing);
        let yier_image = self
            .sprites
            .clip(BearKind::Yier, snap.duo_yier_clip)
            .frame(snap.duo_yier_frame, Facing::Right);
        let bubu_image = self
            .sprites
            .clip(BearKind::Bubu, snap.duo_bubu_clip)
            .frame(snap.duo_bubu_frame, Facing::Right);

        let win_w = (DUO_TYPING_BASE_W * self.scale).round();
        let kb_w = (302.0 * self.scale).round();
        let kb_m = keyboard_metrics(kb_w);
        let shadow_pad_b = (14.0 * self.scale).round();

        // 两只小熊各自 138px（不透明体宽约 105px），中心相距 122px 紧挨趴在宽版键盘后方
        let bear_size = (138.0 * self.scale).round();
        let win_cx = win_w * 0.5;
        let app = cx.global::<AppState>();
        let music = if app.save.preferences.music_groove_enabled {
            app.music_env.music_snapshot()
        } else {
            Default::default()
        };
        let env = app.music_env.env_snapshot();
        let in_meeting = app.save.preferences.env_awareness_enabled
            && env.foreground_category == AppCategory::MeetingOrRecording;
        let pocket_count = app.pocket.len();
        let shred_elapsed = app
            .pocket
            .shred_paper_elapsed(BearKind::Yier)
            .or_else(|| app.pocket.shred_paper_elapsed(BearKind::Bubu));

        let games = &app.play;
        let (costume, tuck) = play::typing_pose(games.costume(
            (self.x + win_cx) * self.dpi_scale,
            shred_elapsed.or(snap.paper_elapsed),
        ));
        // 收手机时两颗脑袋仍挨着，从共用原画的中心距滑回各自的键区。
        let pair_half_span = (61.0 - 16.0 * tuck) * self.scale;
        let desk_recoil = snap.desk_recoil * 1.2 * self.scale;
        let kb_bottom = (shadow_pad_b - desk_recoil).max(2.0);

        let yier_squash = snap.duo_yier_pulse.max(0.0);
        let bubu_squash = snap.duo_bubu_pulse.max(0.0);
        let yier_w = bear_size * (1.0 + 0.018 * yier_squash);
        let yier_h = bear_size * (1.0 - 0.022 * yier_squash);
        let bubu_w = bear_size * (1.0 + 0.018 * bubu_squash);
        let bubu_h = bear_size * (1.0 - 0.022 * bubu_squash);

        let yier_left =
            win_cx - pair_half_span - yier_w * 0.5 + snap.duo_yier_lean_x * 2.2 * self.scale;
        let bubu_left =
            win_cx + pair_half_span - bubu_w * 0.5 + snap.duo_bubu_lean_x * 2.2 * self.scale;

        // 对齐胸口和键盘远端，拍下的爪子搭在第一排键帽上。
        let yier_torso_from_bottom = yier_h * (20.0 / 256.0);
        let bubu_torso_from_bottom = bubu_h * (20.0 / 256.0);
        let desk_top = kb_bottom + kb_m.total_height;
        let kb_top_y = desk_top - (5.0 - 4.0 * tuck) * self.scale;

        // 按键时向下轻拍（正脉冲降低 bottom），同侧回弹微抬，待机双熊错峰轻柔呼吸；放歌时踩点点头摇摆
        let music_bob = if music.active && !in_meeting && snap.tier == TypingTier::Idle {
            music.beat_pulse * 3.8 * self.scale
        } else {
            0.0
        };
        let (yier_breath, bubu_breath) = match snap.tier {
            TypingTier::Idle => (
                (self.elapsed * 2.3).sin() * 1.0 * self.scale + music_bob,
                (self.elapsed * 2.3 + 0.9).sin() * 1.0 * self.scale + music_bob * 0.92,
            ),
            TypingTier::Sweat => (
                (self.elapsed * 3.1).sin() * 0.55 * self.scale,
                (self.elapsed * 3.1 + 0.8).sin() * 0.55 * self.scale,
            ),
            _ => (0.0, 0.0),
        };
        let yier_bottom =
            (kb_top_y - yier_torso_from_bottom - snap.duo_yier_pulse * 1.9 * self.scale + yier_breath)
                .max(0.0);
        let bubu_bottom =
            (kb_top_y - bubu_torso_from_bottom - snap.duo_bubu_pulse * 1.9 * self.scale + bubu_breath)
                .max(0.0);

        let opacity = if self.click_through {
            0.74
        } else if in_meeting {
            0.84
        } else {
            1.0
        };

        let hiding = games.hiding();
        let message = if hiding {
            games.hint().map(str::to_owned)
        } else {
            self.bubble.clone()
        };
        let figures = if let Some(pose) = costume {
            let together = pose.phone_scene() && self.sprites.has_custom_phone_art();
            let height = if together { 126.0 } else { 106.0 } * self.scale;
            div().absolute().left_0().right_0().bottom(px(desk_top - 3.0 * self.scale))
                .flex().items_end().justify_center().gap(px(12.0 * self.scale)).opacity(opacity)
                .when(!together && !hiding, |row| row.child(
                    play::figure(&self.sprites, BearKind::Yier, pose, height, false)
                ))
                .child(play::figure(&self.sprites, BearKind::Bubu, pose, height, together))
        } else {
            div().absolute().size_full().opacity(opacity)
                .when(!hiding, |root| root.child(
                    div().absolute().left(px(yier_left)).bottom(px(yier_bottom))
                        .w(px(yier_w)).h(px(yier_h))
                        .child(img(yier_image).size_full().object_fit(ObjectFit::Contain))
                ))
                .child(
                    div().absolute().left(px(bubu_left)).bottom(px(bubu_bottom))
                        .w(px(bubu_w)).h(px(bubu_h))
                        .child(img(bubu_image).size_full().object_fit(ObjectFit::Contain))
                )
        };

        div()
            .id("duo-typing-overlay")
            .size_full()
            .relative()
            .cursor_grab()
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .rounded(px(20.0))
                    .bg(rgba(0xFFF5E944))
                    .border_2()
                    .border_color(rgba(0xE07A5FCC))
            })
            .on_drop::<ExternalPaths>(|paths: &ExternalPaths, _, cx| {
                let dropped = paths.paths().to_vec();
                cx.defer(move |cx| pocket::handle_dropped_paths(BearKind::Yier, &dropped, cx));
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_left_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .on_scroll(cx.listener(Self::on_scroll))
            // 下层：现代奶白 3D 宽版 60% 机械键盘（左半区草莓粉光 + 右半区蜂蜜杏光 + 涟漪星尘）
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(kb_bottom))
                    .opacity(opacity)
                    .flex()
                    .justify_center()
                    .child(self.keyboard.element(&snap, kb_w, facing, KeyboardTheme::DuoShared, cx)),
            )
            .children(desk_snack(
                cx.global::<AppState>().desk_snack, &self.sprites, self.scale, desk_top,
                snap.duo_yier_pulse.max(snap.duo_bubu_pulse), opacity,
            ))
            .child(figures)
            .when_some(snap.space_heart_progress.filter(|_| costume.is_none() && !hiding), |root, progress| {
                let (lift, pop, alpha) = heart_motion(progress);
                let size = 18.0 * pop * self.scale;
                root.child(
                    div().absolute().bottom(px(desk_top + (5.0 + lift) * self.scale))
                        .left_0().right_0().flex().justify_center()
                        .opacity(alpha * opacity)
                        .font_family("Segoe UI Symbol")
                        .text_size(px(size)).line_height(px(size))
                        .text_color(rgb(0xF3798E)).child("♥"),
                )
            })
            .when(pocket_count > 0 && !self.click_through, |root| {
                root.child(
                    div()
                        .id("pocket-badge-duo")
                        .absolute()
                        .right(px(12.0))
                        .bottom(px(12.0))
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(rgba(0xFFF5E9EC))
                        .border_1()
                        .border_color(rgb(0xC88A74))
                        .shadow_sm()
                        .cursor_pointer()
                        .font_family("Microsoft YaHei UI")
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0x9B4937))
                        .hover(|s| s.bg(rgb(0xF6DDD0)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                            cx.defer(pocket::toggle_pocket_window);
                        })
                        .child(format!("兜 {pocket_count}")),
                )
            })
            .when_some(message, |root, text| {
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
                                .px(px(10.0))
                                .py(px(3.0))
                                .rounded_full()
                                .bg(rgba(0xFFFBF6F2))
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
    }
}
