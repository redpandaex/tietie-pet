//! 透明无边框置顶宠物浮窗 View（常规 180×180；单熊键盘同步模式自动平滑切换为 238×248 键桌浮窗）。
//!
//! - 60 FPS 异步循环推进 `PetSimulation` 状态机与 `FramePlayer` 帧动画；
//! - 左键按下位移 > 5px 进入自定义平滑拖拽（Win32 `GetCursorPos` + `SetWindowPos`，免受 Aero Snap 干扰），
//!   松手进入重力下落与 Q 弹着陆（单熊键盘模式下松手直接留在目标位置方便任意摆放）；
//! - 左键轻点触发摸头冒爱心（连戳 5 次鼓嘴生气）；
//! - 开启「单熊键盘」后切换正面打字序列帧并在正下方渲染 60% 实体机械键盘，实时跟随真实按键与手速流汗；
//! - 右键呼出快捷菜单。

use std::time::{Duration, Instant};

use gpui_kit::{
    Context, ExternalPaths, FontWeight, MouseButton, MouseDownEvent, ObjectFit, ScrollEvent,
    Window, div, img, prelude::*, px, rgb, rgba, size,
};
use tietie_assets::FramePlayer;
use tietie_core::{
    AppCategory, BearKind, DuoSceneKind, Facing, PerchSurface, PetAction, PetConfig, PetSimulation,
    SnackKind, TypingTier, WorkArea, ambient_line_for_pack,
};

use crate::keyboard_ui::{KeyboardCache, KeyboardTheme, desk_snack, keyboard_metrics};
use crate::platform::{
    self, DockedWindowStatus, DockedWindowTarget, NativeWindowHandle, PhysicalPoint,
    RawKeyboardMonitor,
};
use crate::play;
use crate::pocket;
use crate::sprites::SpriteCache;
use crate::state::{self, AppState, ProximityAction};

const TICK_INTERVAL: Duration = Duration::from_millis(16);
const CALM_TICK_INTERVAL: Duration = Duration::from_millis(33);
const PAUSED_TICK_INTERVAL: Duration = Duration::from_millis(160);
const DRAG_THRESHOLD_LOGICAL: f32 = 5.0;
const DOCK_SNAP_ABOVE_DIP: f32 = 52.0;
const DOCK_SNAP_BELOW_DIP: f32 = 64.0;
pub const SOLO_TYPING_BASE_W: f32 = 238.0;
const SOLO_TYPING_BASE_H: f32 = 248.0;

#[derive(Debug, Clone, Copy)]
enum PointerState {
    Idle,
    Pressed {
        start_cursor: PhysicalPoint,
        start_origin_x: f32,
        start_origin_y: f32,
        start_scale: f32,
    },
    Dragging {
        start_cursor: PhysicalPoint,
        start_origin_x: f32,
        start_origin_y: f32,
        start_scale: f32,
    },
}

pub struct PetOverlayView {
    kind: BearKind,
    native_handle: Option<NativeWindowHandle>,
    sprites: SpriteCache,
    raw_keyboard: RawKeyboardMonitor,
    keyboard: KeyboardCache,
    sim: PetSimulation,
    player: FramePlayer,
    pointer: PointerState,
    click_through: bool,
    paused_for_duo: bool,
    hidden_for_phone: bool,
    typing_solo: bool,
    woke_from_nap: bool,
    last_typing_presses: u64,
    coding_paper_notified: bool,
    docked_host: Option<DockedWindowTarget>,
    solo_dock_offset_x: f32,
    hidden_by_dock_occlusion: bool,
    dock_poll_counter: u32,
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
            keyboard: KeyboardCache::default(),
            sim,
            player: FramePlayer::new("idle"),
            pointer: PointerState::Idle,
            click_through,
            paused_for_duo: false,
            hidden_for_phone: false,
            typing_solo: false,
            woke_from_nap: false,
            last_typing_presses: 0,
            coding_paper_notified: false,
            docked_host: None,
            solo_dock_offset_x: 0.0,
            hidden_by_dock_occlusion: false,
            dock_poll_counter: 0,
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

        // 60Hz 驱动活跃动画与拖拽；待机/睡眠自动降至 30Hz 降唤醒，隐藏态降频至 160ms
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

    pub fn is_sleeping(&self) -> bool {
        !self.typing_solo && self.sim.action == PetAction::Sleep
    }

    pub fn is_busy_for_auto_hug(&self) -> bool {
        !matches!(self.pointer, PointerState::Idle)
            || matches!(
                self.sim.action,
                PetAction::Sleep | PetAction::Eat | PetAction::Drag | PetAction::Fall
            )
            || self.hidden_by_dock_occlusion
            || self.hidden_for_phone
    }

    pub fn start_manual_nap(&mut self, cx: &mut Context<Self>) {
        if self.can_play() {
            self.sim.start_manual_nap();
            cx.notify();
        }
    }

    pub fn sync_phone_hidden(&mut self, hidden: bool) {
        if self.hidden_for_phone == hidden {
            return;
        }
        self.hidden_for_phone = hidden;
        if let Some(native) = self.native_handle {
            let visible = !hidden && !self.paused_for_duo && !self.hidden_by_dock_occlusion;
            platform::set_window_visible(native, visible);
        }
    }

    pub fn restore_after_hide(&mut self) {
        if !self.paused_for_duo
            && !self.hidden_by_dock_occlusion
            && !self.hidden_for_phone
            && let Some(native) = self.native_handle
        {
            platform::set_window_visible(native, true);
        }
    }

    pub fn can_play(&self) -> bool {
        matches!(self.pointer, PointerState::Idle)
            && !matches!(self.sim.action, PetAction::Drag | PetAction::Fall)
            && !self.hidden_by_dock_occlusion
    }

    pub fn can_join_phone(&self) -> bool {
        self.docked_host.is_none() && self.can_play()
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

    pub fn set_sprites(&mut self, sprites: SpriteCache, cx: &mut Context<Self>) {
        self.sprites = sprites;
        self.player = FramePlayer::new(self.sim.action.clip_key());
        cx.notify();
    }

    pub fn set_paused_for_duo(&mut self, paused: bool, cx: &mut Context<Self>) {
        self.paused_for_duo = paused;
        if paused {
            self.docked_host = None;
            self.hidden_by_dock_occlusion = false;
            self.hidden_for_phone = false;
            self.sim.undock(false);
            self.pointer = PointerState::Idle;
            self.sim.vx = 0.0;
            self.sim.vy = 0.0;
            self.sim.action = PetAction::Idle;
        }
        self.last_tick = Instant::now();
        cx.notify();
    }

    /// 计算挂载到窗口顶边时的有效落脚 Y 坐标：
    /// 普通浮动窗直接落在窗口外顶边 `host_top`；若窗口最大化或贴近屏顶，则轻贴屏顶内缘确保小熊完整可见、不裁切耳朵。
    fn effective_dock_top_y(&self, host_top: f32, work_area: WorkArea) -> f32 {
        let win_h = self.current_window_h();
        if self.typing_solo {
            let bottom_pad = (12.0 * self.pet_scale).round();
            let top_transparent = 20.0 * self.pet_scale;
            let min_top = work_area.top + win_h - bottom_pad - top_transparent;
            host_top.max(min_top)
        } else {
            let top_transparent = 30.0 * self.pet_scale;
            let min_top = work_area.top + win_h - self.sim.config.floor_overlap - top_transparent;
            host_top.max(min_top)
        }
    }

    fn solo_dock_bounds_x(host_left: f32, host_right: f32, win_w: f32) -> (f32, f32) {
        let min_x = host_left - win_w * 0.10;
        let max_x = host_right - win_w * 0.90;
        if max_x >= min_x {
            (min_x, max_x)
        } else {
            let centered = (host_left + host_right - win_w) * 0.5;
            (centered, centered)
        }
    }

    fn clear_dock(&mut self, start_fall: bool) {
        self.docked_host = None;
        if self.hidden_by_dock_occlusion {
            self.hidden_by_dock_occlusion = false;
            if !self.paused_for_duo
                && let Some(handle) = self.native_handle
            {
                platform::set_window_visible(handle, true);
            }
        }
        if self.typing_solo {
            let win_w = self.current_window_w();
            let win_h = self.current_window_h();
            let min_x = self.sim.work_area.left;
            let max_x = (self.sim.work_area.right() - win_w).max(min_x);
            let min_y = self.sim.work_area.top;
            let max_y = (self.sim.work_area.bottom() - win_h + (8.0 * self.pet_scale).round())
                .max(min_y);
            self.sim.x = self.sim.x.clamp(min_x, max_x);
            self.sim.y = self.sim.y.clamp(min_y, max_y);
            if let Some(handle) = self.native_handle {
                platform::move_window_logical(
                    handle,
                    self.sim.x,
                    self.sim.y,
                    self.scale_factor,
                    false,
                );
            }
        } else {
            self.sim.undock(start_fall);
        }
    }

    fn try_dock_after_drag(
        &mut self,
        origin_scale: f32,
        release_cursor: Option<PhysicalPoint>,
    ) -> bool {
        let win_w = self.current_window_w();
        let win_h = self.current_window_h();
        let bottom_pad = if self.typing_solo {
            (12.0 * self.pet_scale).round()
        } else {
            self.sim.config.floor_overlap
        };
        let actual_dpi = self
            .native_handle
            .map(|h| platform::work_area_for_window(h).1)
            .unwrap_or(origin_scale)
            .max(0.5);
        let origin_phys_x = (self.sim.x * origin_scale).round() as i32;
        let origin_phys_y = (self.sim.y * origin_scale).round() as i32;
        let foot_x_phys = origin_phys_x + (win_w * 0.5 * actual_dpi).round() as i32;
        let foot_y_phys = origin_phys_y + ((win_h - bottom_pad) * actual_dpi).round() as i32;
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

        let target_scale = target.dpi_scale.max(0.5);
        self.scale_factor = target_scale;
        self.sim.set_work_area(target.work_area);

        let host_left = target.rect.left as f32 / target_scale;
        let host_right = target.rect.right as f32 / target_scale;
        let host_top = self.effective_dock_top_y(
            target.rect.top as f32 / target_scale,
            target.work_area,
        );
        let foot_x_log = foot_x_phys as f32 / target_scale;

        if self.typing_solo {
            let (min_x, max_x) = Self::solo_dock_bounds_x(host_left, host_right, win_w);
            self.sim.x = (foot_x_log - win_w * 0.5).clamp(min_x, max_x);
            self.sim.y = host_top - win_h + bottom_pad + 1.0;
            self.solo_dock_offset_x = self.sim.x - host_left;
        } else {
            self.sim.x = foot_x_log - win_w * 0.5;
            self.sim.dock_to_perch(PerchSurface {
                left: host_left,
                right: host_right,
                top_y: host_top,
            });
        }

        self.docked_host = Some(target);
        self.hidden_by_dock_occlusion = false;
        self.dock_poll_counter = 0;

        if let Some(handle) = self.native_handle {
            platform::move_window_logical(handle, self.sim.x, self.sim.y, target_scale, true);
        }
        true
    }

    fn poll_docked_host(&mut self) -> bool {
        let Some(mut target) = self.docked_host else {
            return false;
        };
        self.dock_poll_counter = self.dock_poll_counter.wrapping_add(1);
        let poll_stride = if self.hidden_by_dock_occlusion { 1 } else { 2 };
        if !self.dock_poll_counter.is_multiple_of(poll_stride) {
            return false;
        }

        let win_w = self.current_window_w();
        let win_h = self.current_window_h();
        let sample_x_phys =
            ((self.sim.x + win_w * 0.5) * self.scale_factor.max(0.5)).round() as i32;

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
                self.scale_factor = s;
                self.sim.set_work_area(work_area);

                let host_left = rect.left as f32 / s;
                let host_right = rect.right as f32 / s;
                let host_top = self.effective_dock_top_y(rect.top as f32 / s, work_area);

                let prev_x = self.sim.x;
                let prev_y = self.sim.y;
                if self.typing_solo {
                    let bottom_pad = (12.0 * self.pet_scale).round();
                    let (min_x, max_x) = Self::solo_dock_bounds_x(host_left, host_right, win_w);
                    self.sim.x = (host_left + self.solo_dock_offset_x).clamp(min_x, max_x);
                    self.sim.y = host_top - win_h + bottom_pad + 1.0;
                } else {
                    self.sim.update_perch(PerchSurface {
                        left: host_left,
                        right: host_right,
                        top_y: host_top,
                    });
                }

                let moved = (self.sim.x - prev_x).abs() >= 0.25
                    || (self.sim.y - prev_y).abs() >= 0.25;
                let restored = self.hidden_by_dock_occlusion;
                if restored {
                    self.hidden_by_dock_occlusion = false;
                }
                if (moved || restored)
                    && let Some(handle) = self.native_handle
                {
                    platform::move_window_logical(handle, self.sim.x, self.sim.y, s, restored);
                    if restored && !self.paused_for_duo {
                        platform::set_window_visible(handle, true);
                    }
                }
                moved || restored
            }
            DockedWindowStatus::Occluded => {
                if !self.hidden_by_dock_occlusion {
                    self.hidden_by_dock_occlusion = true;
                    if let Some(handle) = self.native_handle {
                        platform::set_window_visible(handle, false);
                    }
                }
                false
            }
            DockedWindowStatus::Detached => {
                self.clear_dock(!self.typing_solo);
                true
            }
        }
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
        self.clear_dock(false);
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

        if let Some(target) = self.docked_host {
            let s = target.dpi_scale.max(0.5);
            let host_left = target.rect.left as f32 / s;
            let host_right = target.rect.right as f32 / s;
            let host_top = self.effective_dock_top_y(target.rect.top as f32 / s, target.work_area);
            if self.typing_solo {
                let bottom_pad = (12.0 * self.pet_scale).round();
                let (min_x, max_x) = Self::solo_dock_bounds_x(host_left, host_right, win_w);
                self.sim.x = (anchor_center_x - win_w * 0.5).clamp(min_x, max_x);
                self.sim.y = host_top - win_h + bottom_pad + 1.0;
                self.solo_dock_offset_x = self.sim.x - host_left;
            } else {
                self.sim.update_perch(PerchSurface {
                    left: host_left,
                    right: host_right,
                    top_y: host_top,
                });
                let (min_x, max_x) = self.sim.surface_bounds_x();
                self.sim.x = (anchor_center_x - win_w * 0.5).clamp(min_x, max_x);
                self.sim.y = self.sim.surface_floor_y();
            }
        } else {
            let max_x = (self.sim.work_area.right() - win_w).max(self.sim.work_area.left);
            self.sim.x = (anchor_center_x - win_w * 0.5).clamp(self.sim.work_area.left, max_x);
            if self.typing_solo {
                self.sim.y = self.sim.work_area.bottom() - win_h + (8.0 * self.pet_scale).round();
            } else if !matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
                self.sim.y = self.sim.floor_y();
            }
        }

        window.resize(size(px(win_w), px(win_h)));
        if let Some(handle) = self.native_handle {
            let dpi_scale = if let Some(target) = self.docked_host {
                target.dpi_scale.max(0.5)
            } else {
                let (area, dpi) = platform::work_area_for_window(handle);
                self.sim.set_work_area(area);
                dpi
            };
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
        self.docked_host = None;
        self.hidden_by_dock_occlusion = false;
        self.hidden_for_phone = false;
        self.sim.undock(false);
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
        self.docked_host = None;
        self.hidden_by_dock_occlusion = false;
        self.hidden_for_phone = false;
        self.sim.undock(false);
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
        if !self.typing_solo && self.sim.start_eating() {
            self.player = FramePlayer::new(PetAction::Eat.clip_key());
        }
        self.sim
            .show_bubble(self.sprites.pack.snack_reaction_line(snack, self.kind), 2.8);
        cx.notify();
    }

    /// 响应伴生面板的「摸头互动」按钮（悬空拖拽或打字模式时不打断当前键盘态，仅弹气泡）。
    pub fn trigger_pat_reaction(&mut self, cx: &mut Context<Self>) {
        if self.typing_solo {
            let line = match self.kind {
                BearKind::Yier => "边打字边摸头好开心~",
                BearKind::Bubu => "收到贴贴能量！",
            };
            self.sim.show_bubble(line, 2.0);
        } else {
            self.sim.on_pat();
            if self.sim.action != PetAction::Angry {
                self.ambient_seed = self.ambient_seed.wrapping_add(1);
                let line = self.sprites.pack.pat_line(self.kind, self.ambient_seed);
                self.sim.show_bubble(line, 2.2);
            }
        }
        cx.notify();
    }

    pub fn show_custom_bubble(&mut self, text: impl Into<String>, secs: f32, cx: &mut Context<Self>) {
        self.sim.show_bubble(text.into(), secs);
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
        let partner = match self.kind {
            BearKind::Yier => self.sprites.pack.slot_name(BearKind::Bubu),
            BearKind::Bubu => self.sprites.pack.slot_name(BearKind::Yier),
        };
        let line = format!("{partner}贴贴~");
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
        self.woke_from_nap = cx.global_mut::<AppState>().play.breaks.wake_up();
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
                start_scale: self.scale_factor.max(0.5),
            };
        } else {
            if self.typing_solo {
                let line = if self.woke_from_nap {
                    match self.kind {
                        BearKind::Yier => "唔……醒啦，继续敲字~",
                        BearKind::Bubu => "醒啦，爪爪放回键盘上。",
                    }
                } else {
                    "敲字加油~"
                };
                self.woke_from_nap = false;
                self.sim.show_bubble(line, 2.0);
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
        if self.paused_for_duo
            || (self.kind == BearKind::Yier && cx.global::<AppState>().play.hiding())
        {
            self.last_tick = Instant::now();
            return PAUSED_TICK_INTERVAL;
        }

        play::check_return(cx);
        let share_phone = self.kind == BearKind::Bubu && cx.global::<AppState>().play.sharing_phone();
        self.sync_phone_hidden(share_phone);
        if share_phone {
            self.last_tick = Instant::now();
            return PAUSED_TICK_INTERVAL;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;
        self.elapsed += dt;
        if self.elapsed > 3600.0 {
            self.elapsed %= std::f32::consts::TAU * 100.0;
        }

        // 定期刷新显示器工作区（未挂载时应对任务栏自动隐藏/分辨率变更/多屏拖拽）
        self.work_area_sync_counter = self.work_area_sync_counter.wrapping_add(1);
        if self.docked_host.is_none()
            && self.work_area_sync_counter.is_multiple_of(45)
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
                start_scale,
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    let woke = std::mem::take(&mut self.woke_from_nap);
                    if self.typing_solo {
                        let line = if woke {
                            match self.kind {
                                BearKind::Yier => "唔……醒啦，继续敲字~",
                                BearKind::Bubu => "醒啦，爪爪放回键盘上。",
                            }
                        } else {
                            match self.kind {
                                BearKind::Yier => "打字能量 +1~",
                                BearKind::Bubu => "继续保持节奏！",
                            }
                        };
                        self.sim.show_bubble(line, 2.0);
                    } else if !cx.global::<AppState>().play.hiding() {
                        self.sim.on_pat();
                        if self.sim.action != PetAction::Angry {
                            self.ambient_seed = self.ambient_seed.wrapping_add(1);
                            let line = self.sprites.pack.pat_line(self.kind, self.ambient_seed);
                            self.sim.show_bubble(line, 2.2);
                        }
                    }
                    pat_triggered = true;
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / start_scale;
                    let dy = (cur.y - start_cursor.y) as f32 / start_scale;
                    if (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD_LOGICAL {
                        self.woke_from_nap = false;
                        self.clear_dock(false);
                        // 共享看手机时若用户直接拖起一二，立即结束共享态并恢复布布窗口。
                        if cx.global::<AppState>().play.sharing_phone() {
                            cx.defer(play::dismiss_breaks);
                        }
                        self.scale_factor = start_scale;
                        self.pointer = PointerState::Dragging {
                            start_cursor,
                            start_origin_x,
                            start_origin_y,
                            start_scale,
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
                start_scale,
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    let release_cursor = platform::cursor_pos_physical();
                    if let Some(cur) = release_cursor {
                        let dx = (cur.x - start_cursor.x) as f32 / start_scale;
                        let dy = (cur.y - start_cursor.y) as f32 / start_scale;
                        self.sim.x = start_origin_x + dx;
                        self.sim.y = start_origin_y + dy;
                    }
                    self.scale_factor = start_scale;
                    if !self.try_dock_after_drag(start_scale, release_cursor) {
                        if let Some(handle) = self.native_handle {
                            let (area, scale) = platform::work_area_for_window(handle);
                            if (scale - start_scale).abs() > 0.01 {
                                let ratio = start_scale / scale.max(0.5);
                                self.sim.x *= ratio;
                                self.sim.y *= ratio;
                            }
                            self.scale_factor = scale;
                            self.sim.set_work_area(area);
                        }
                        if !self.typing_solo {
                            self.sim.end_drag();
                        }
                    }
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / start_scale;
                    let dy = (cur.y - start_cursor.y) as f32 / start_scale;
                    self.scale_factor = start_scale;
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

        if matches!(self.pointer, PointerState::Idle) && self.docked_host.is_some() {
            let _ = self.poll_docked_host();
        }

        if self.hidden_by_dock_occlusion {
            return PAUSED_TICK_INTERVAL;
        }

        // 单熊键盘模式：跳过常规漫步/重力/合体逻辑，推进气泡倒计时、打字自动唤醒与拖拽坐标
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
            self.sim.tick_bubble(dt);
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
                            && app.music_env.env_snapshot().foreground_category
                                == AppCategory::Coding
                    };
                    if is_coding {
                        let line = match self.kind {
                            BearKind::Yier => "写不动先喝口防脱发奶茶~",
                            BearKind::Bubu => "先 git commit 一下吧！",
                        };
                        self.sim.show_bubble(line, 3.2);
                    }
                }
            } else {
                self.coding_paper_notified = false;
            }
            let (music_active, shred_active) = {
                let app = cx.global::<AppState>();
                (
                    app.save.preferences.music_groove_enabled && app.music_env.music_snapshot().active,
                    app.pocket.shred_paper_elapsed(self.kind).is_some(),
                )
            };
            let active = !matches!(self.pointer, PointerState::Idle)
                || snap.tier != TypingTier::Idle
                || !snap.key_glow.is_empty()
                || !snap.ripples.is_empty()
                || snap.paper_elapsed.is_some()
                || music_active
                || shred_active
                || cx.global::<AppState>().play.breaks.scene(now).is_some()
                || cx.global::<AppState>().desk_snack.is_some();
            cx.notify();
            return if active {
                TICK_INTERVAL
            } else {
                CALM_TICK_INTERVAL
            };
        }

        let in_play_scene = {
            let app = cx.global::<AppState>();
            app.play.hiding()
                || app.play.breaks.scene(now).is_some()
                || app.pocket.shred_paper_elapsed(self.kind).is_some()
        };
        if in_play_scene && !matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            self.sim.tick_bubble(dt);
            cx.notify();
            return TICK_INTERVAL;
        }
        let outcome = self.sim.step(dt);

        // 待机时按主导性格偶尔冒出暖心本地气泡（会议/录屏模式下自动静默防社死）
        if self.sim.action == PetAction::Idle && self.sim.bubble.is_none() {
            self.ambient_elapsed += dt;
            if self.ambient_elapsed >= self.next_ambient_at {
                self.ambient_elapsed = 0.0;
                self.ambient_seed = self.ambient_seed.wrapping_add(1);
                self.next_ambient_at = 36.0 + ((self.ambient_seed * 7) % 21) as f32;
                let (muted, in_meeting, personality, mood) = {
                    let app = cx.global::<AppState>();
                    let meeting = app.save.preferences.env_awareness_enabled
                        && app.music_env.env_snapshot().foreground_category
                            == AppCategory::MeetingOrRecording;
                    (
                        app.save.preferences.muted,
                        meeting,
                        app.save.growth.personality.dominant(),
                        app.save.growth.stats.mood,
                    )
                };
                if !muted && !in_meeting {
                    let line = ambient_line_for_pack(
                        self.sprites.pack,
                        self.kind,
                        personality,
                        mood,
                        self.ambient_seed,
                    );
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
                && self.docked_host.is_none()
                && !self.is_busy_for_auto_hug();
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
                        let scene = {
                            let app = cx.global::<AppState>();
                            let in_meeting = app.save.preferences.env_awareness_enabled
                                && app.music_env.env_snapshot().foreground_category
                                    == AppCategory::MeetingOrRecording;
                            if !in_meeting
                                && app.save.preferences.music_groove_enabled
                                && app.music_env.music_snapshot().active
                                && app.sprites.duo_clip(DuoSceneKind::Dance).is_some()
                            {
                                DuoSceneKind::Dance
                            } else {
                                DuoSceneKind::Hug
                            }
                        };
                        state::start_duo_scene(scene, Some(mid_x), true, cx);
                    });
                }
            }
        }

        let (music_active, overheating, holding_burst) = {
            let app = cx.global::<AppState>();
            let env = app.music_env.env_snapshot();
            let in_meeting = app.save.preferences.env_awareness_enabled
                && env.foreground_category == AppCategory::MeetingOrRecording;
            (
                app.save.preferences.music_groove_enabled
                    && !in_meeting
                    && app.music_env.music_snapshot().active,
                app.save.preferences.env_awareness_enabled && env.overheating,
                app.pocket.is_holding_burst(self.kind),
            )
        };

        let clip_key = self.sim.action.clip_key();
        let _clip_switched = self.player.set_clip(clip_key);
        let clip = self.sprites.clip(self.kind, clip_key);
        let _frame_advanced = if let Some(durations) = &clip.frame_durations {
            self.player.advance_durations(dt, durations, clip.looping)
        } else {
            self.player.advance(dt, clip.fps, clip.len(), clip.looping)
        };

        cx.notify();
        let calm = matches!(self.pointer, PointerState::Idle)
            && matches!(self.sim.action, PetAction::Idle | PetAction::Sleep)
            && !outcome.window_moved
            && !music_active
            && !overheating
            && !holding_burst
            && (self.sim.scale_x - 1.0).abs() < 0.005
            && (self.sim.scale_y - 1.0).abs() < 0.005
            && self.sim.action_elapsed() > 0.5;
        if calm {
            CALM_TICK_INTERVAL
        } else {
            TICK_INTERVAL
        }
    }

    fn render_solo_typing(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let facing = cx.global::<AppState>().save.preferences.keyboard_facing;
        let snap = self.raw_keyboard.snapshot(facing);
        let clip = self.sprites.clip(self.kind, snap.solo_clip);
        // 正面 Bongo Cat 趴键盘图严格保持原始正面朝向，确保画面左右爪与键盘左右半区 1:1 对应
        let frame_image = clip.frame(snap.solo_frame, Facing::Right);

        let win_w = self.current_window_w();
        let kb_w = (218.0 * self.pet_scale).round();
        let kb_m = keyboard_metrics(kb_w);
        let shadow_pad_b = (12.0 * self.pet_scale).round();

        let sprite_size = (150.0 * self.pet_scale).round();
        // 256×256 帧的胸口截断线在 y=236，爪子略微越过桌沿。
        let press_squash = snap.solo_pulse.max(0.0);
        let sprite_w = sprite_size * (1.0 + 0.018 * press_squash);
        let sprite_h = sprite_size * (1.0 - 0.022 * press_squash);
        let torso_from_bottom = sprite_h * (20.0 / 256.0);
        let press_down = snap.solo_pulse * 1.9 * self.pet_scale;
        let desk_recoil = snap.desk_recoil * 1.1 * self.pet_scale;
        let lean_px = snap.solo_lean_x * 2.8 * self.pet_scale;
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
        let shred_elapsed = app.pocket.shred_paper_elapsed(self.kind);

        let music_bob = if music.active && !in_meeting && snap.tier == TypingTier::Idle {
            music.beat_pulse * 3.8 * self.pet_scale
        } else {
            0.0
        };
        let breath = match snap.tier {
            TypingTier::Idle => (self.elapsed * 2.3).sin() * 1.0 * self.pet_scale + music_bob,
            TypingTier::Sweat => (self.elapsed * 3.1).sin() * 0.55 * self.pet_scale,
            _ => 0.0,
        };
        let kb_bottom = (shadow_pad_b - desk_recoil).max(2.0);
        let games = &app.play;
        let (costume, tuck) = play::typing_pose(games.costume(
            (self.sim.x + win_w * 0.5) * self.scale_factor,
            shred_elapsed.or(snap.paper_elapsed),
        ));
        let sprite_bottom = (kb_bottom + kb_m.total_height
            - (4.0 + 4.0 * tuck) * self.pet_scale
            - torso_from_bottom
            - press_down
            + breath)
            .max(0.0);

        let theme = match self.kind {
            BearKind::Yier => KeyboardTheme::Yier,
            BearKind::Bubu => KeyboardTheme::Bubu,
        };
        let opacity = if self.click_through {
            0.74
        } else if in_meeting {
            0.84
        } else {
            1.0
        };

        let message = games.hint().map(str::to_owned).or_else(|| self.sim.bubble.clone());
        let bear = if let Some(pose) = costume {
            play::figure(&self.sprites, self.kind, pose, 115.0 * self.pet_scale, false)
        } else {
            div().ml(px(lean_px)).w(px(sprite_w)).h(px(sprite_h))
                .child(img(frame_image).size_full().object_fit(ObjectFit::Contain))
        };
        let bear_bottom = if costume.is_some() {
            kb_bottom + kb_m.total_height - 3.0 * self.pet_scale
        } else {
            sprite_bottom
        };

        let overlay_id = match self.kind {
            BearKind::Yier => "pet-overlay-yier",
            BearKind::Bubu => "pet-overlay-bubu",
        };

        let kind = self.kind;
        div()
            .id(overlay_id)
            .size_full()
            .relative()
            .cursor_grab()
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .rounded(px(18.0))
                    .bg(rgba(0xFFF5E944))
                    .border_2()
                    .border_color(rgba(0xE07A5FCC))
            })
            .on_drop::<ExternalPaths>(move |paths: &ExternalPaths, _, cx| {
                let dropped = paths.paths().to_vec();
                cx.defer(move |cx| pocket::handle_dropped_paths(kind, &dropped, cx));
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_left_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(kb_bottom))
                    .opacity(opacity)
                    .flex()
                    .justify_center()
                    .child(self.keyboard.element(&snap, kb_w, facing, theme, cx)),
            )
            .children(desk_snack(
                cx.global::<AppState>().desk_snack, &self.sprites, self.pet_scale,
                kb_bottom + kb_m.total_height, snap.solo_pulse, opacity,
            ))
            // 上层：Bongo Cat 趴键盘小熊（平直胸口紧贴键盘上沿，击键时朝按键方向自然微倾 + 弹性微压）
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(bear_bottom))
                    .opacity(opacity)
                    .flex()
                    .justify_center()
                    .child(bear),
            )
            .when(pocket_count > 0 && !self.click_through, |root| {
                root.child(pocket_badge(self.kind, pocket_count))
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
                                .max_w(px((win_w - 14.0).max(128.0)))
                                .px(px(8.0))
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

impl Render for PetOverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.typing_solo {
            return self.render_solo_typing(cx).into_any_element();
        }

        let app = cx.global::<AppState>();
        let prefs = &app.save.preferences;
        let music = if prefs.music_groove_enabled {
            app.music_env.music_snapshot()
        } else {
            Default::default()
        };
        let env = app.music_env.env_snapshot();
        let in_meeting = prefs.env_awareness_enabled
            && env.foreground_category == AppCategory::MeetingOrRecording;
        let pocket_count = app.pocket.len();
        let hold_burst = app.pocket.is_holding_burst(self.kind);
        let shred_elapsed = app.pocket.shred_paper_elapsed(self.kind);
        let overheating = prefs.env_awareness_enabled && env.overheating;

        let games = &app.play;
        let costume = if matches!(self.sim.action, PetAction::Drag | PetAction::Fall) {
            None
        } else {
            games.costume(self.sim.center_x() * self.scale_factor, shred_elapsed)
        };

        let calm_body = matches!(self.sim.action, PetAction::Idle | PetAction::Walk);
        let grooving = costume.is_none()
            && !self.is_sleeping()
            && !in_meeting
            && !hold_burst
            && calm_body
            && music.active;
        let showing_hot = costume.is_none()
            && !self.is_sleeping()
            && !hold_burst
            && !grooving
            && calm_body
            && overheating;

        let frame_image = if hold_burst
            && let Some(hold_clip) = self.sprites.try_clip(self.kind, "hold")
        {
            hold_clip.frame_at_time(self.elapsed, self.sim.facing)
        } else if grooving {
            if let Some(dance_clip) = self.sprites.try_clip(self.kind, "dance") {
                let speed_mul = (music.bpm / 96.0).clamp(0.75, 1.5);
                dance_clip.frame_at_time(self.elapsed * speed_mul, self.sim.facing)
            } else {
                let fallback_key = if music.is_upbeat() { "happy" } else { "idle" };
                let clip = self.sprites.clip(self.kind, fallback_key);
                clip.frame_at_time(self.elapsed, self.sim.facing)
            }
        } else if showing_hot {
            if let Some(hot_clip) = self.sprites.try_clip(self.kind, "hot") {
                hot_clip.frame_at_time(self.elapsed, self.sim.facing)
            } else {
                let clip = self.sprites.clip(self.kind, "type_sweat");
                clip.frame((self.elapsed * 5.0) as usize, Facing::Right)
            }
        } else {
            let clip_key = self.sim.action.clip_key();
            let clip = self.sprites.clip(self.kind, clip_key);
            clip.frame(self.player.frame_index(), self.sim.facing)
        };

        let win_size = self.sim.config.window_size;
        let base_sprite = win_size * 0.822;
        let min_sprite = base_sprite * 0.76;
        let max_sprite = base_sprite * 1.20;
        let beat_sx = if grooving {
            1.0 + music.beat_pulse * 0.055
        } else {
            1.0
        };
        let beat_sy = if grooving {
            1.0 - music.beat_pulse * 0.042
        } else {
            1.0
        };
        let beat_sway = if grooving {
            let phase = self.elapsed * (music.bpm / 60.0) * std::f32::consts::PI;
            let amp = if music.is_upbeat() { 5.2 } else { 3.2 };
            phase.sin() * amp * self.pet_scale
        } else {
            0.0
        };
        let beat_hop = if grooving {
            music.beat_pulse * if music.is_upbeat() { 8.5 } else { 4.8 } * self.pet_scale
        } else {
            0.0
        };

        let sprite_w =
            (base_sprite * self.sim.render_scale_x * beat_sx).clamp(min_sprite, max_sprite);
        let sprite_h =
            (base_sprite * self.sim.render_scale_y * beat_sy).clamp(min_sprite, max_sprite);
        let sway_margin = self.sim.drag_sway_x + beat_sway;
        let bottom_lift = 2.0 + self.sim.bob_y + beat_hop;

        let sprite_opacity = if self.click_through {
            0.72
        } else if in_meeting {
            0.84
        } else {
            1.0
        };
        let bear = if let Some(pose) = costume {
            let together = games.sharing_phone();
            let height = win_size * if together { 0.59 } else { 0.63 };
            play::figure(&self.sprites, self.kind, pose, height, together)
                .mb(px(self.sim.config.floor_overlap)).opacity(sprite_opacity)
        } else if self.is_sleeping() {
            play::sleeping(&self.sprites, self.kind, win_size * 0.68, self.sim.action_elapsed())
                .mb(px(self.sim.config.floor_overlap))
                .opacity(sprite_opacity)
        } else {
            div().w(px(sprite_w)).h(px(sprite_h)).mb(px(bottom_lift)).ml(px(sway_margin))
                .opacity(sprite_opacity).flex().items_end().justify_center()
                .child(img(frame_image).size_full().object_fit(ObjectFit::Contain))
        };

        let (paper_bg, paper_bg_frost, paper_border, note_color) =
            self.sprites.pack.bubble_palette(self.kind);
        let tail_left = self.kind == BearKind::Yier;

        let bubble_max_w = (win_size - 16.0).max(128.0);
        let message = if games.hiding() {
            games.hint()
        } else {
            self.sim.bubble.as_deref()
        };
        let bubble_el = message.map(|text| {
            let mut card = div()
                .max_w(px(bubble_max_w))
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(12.0))
                .bg(rgba(paper_bg_frost))
                .border_1()
                .border_color(rgb(paper_border))
                .font_family("Microsoft YaHei UI")
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(rgb(0x3C2922))
                .line_clamp(2)
                .shadow_sm()
                .child(text.to_owned());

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

        let kind = self.kind;
        div()
            .id(overlay_id)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .cursor_grab()
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .rounded(px(22.0))
                    .bg(rgba(0xFFF5E944))
                    .border_2()
                    .border_color(rgba(0xE07A5FCC))
            })
            .on_drop::<ExternalPaths>(move |paths: &ExternalPaths, _, cx| {
                let dropped = paths.paths().to_vec();
                cx.defer(move |cx| pocket::handle_dropped_paths(kind, &dropped, cx));
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_left_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(bear)
            .when(grooving && message.is_none(), |root| {
                let note_lift = (self.elapsed * 3.8).sin().abs() * 6.0 * self.pet_scale;
                root.child(
                    div()
                        .absolute()
                        .right(px(16.0 * self.pet_scale))
                        .top(px(24.0 * self.pet_scale - note_lift))
                        .font_family("Segoe UI Symbol")
                        .text_size(px((15.0 + music.beat_pulse * 4.0) * self.pet_scale))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(note_color))
                        .child("♪"),
                )
            })
            .when(pocket_count > 0 && !self.click_through, |root| {
                root.child(pocket_badge(self.kind, pocket_count))
            })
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
            .into_any_element()
    }
}

fn pocket_badge(kind: BearKind, count: usize) -> impl IntoElement {
    let badge_id = match kind {
        BearKind::Yier => "pocket-badge-yier",
        BearKind::Bubu => "pocket-badge-bubu",
    };
    div()
        .id(badge_id)
        .absolute()
        .right(px(8.0))
        .bottom(px(12.0))
        .px(px(6.5))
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
        .child(format!("兜 {count}"))
}
