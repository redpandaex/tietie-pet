//! 双熊共用键盘浮窗（一二管左半区 + 布布管右半区 + 宽版 60% 实体机械键盘）。
//!
//! - 60 FPS 读取 Win32 Raw Input 实时按键快照：真实键帽同步高亮下沉，双熊手掌同步拍击；
//! - 打字加速切换专注皱眉，超过 6.5 键/秒触发狂飙爆汗（`>_<` + 汗滴 + 微震动），停手自动播擦汗缓气帧；
//! - 支持左键拖动自由摆放桌面位置、左键轻点双熊摸头、右键呼出伴生面板、实时缩放与防打扰穿透。

use std::time::{Duration, Instant};

use gpui::{
    Context, MouseButton, MouseDownEvent, ObjectFit, Window, div, img, prelude::*, px, rgb, rgba,
    size,
};
use tietie_core::{Facing, TypingTier, WorkArea};

use crate::keyboard_ui::render_mini_keyboard;
use crate::platform::{self, NativeWindowHandle, PhysicalPoint, RawKeyboardMonitor};
use crate::sprites::SpriteCache;
use crate::state;

const TICK_INTERVAL: Duration = Duration::from_millis(16);
const DRAG_THRESHOLD_LOGICAL: f32 = 5.0;
pub const DUO_TYPING_BASE_W: f32 = 312.0;
pub const DUO_TYPING_BASE_H: f32 = 276.0;

#[derive(Debug, Clone, Copy)]
enum PointerState {
    Idle,
    Pressed {
        start_cursor: PhysicalPoint,
        start_x: f32,
        start_y: f32,
    },
    Dragging {
        start_cursor: PhysicalPoint,
        start_x: f32,
        start_y: f32,
    },
}

pub struct DuoTypingOverlayView {
    native_handle: Option<NativeWindowHandle>,
    sprites: SpriteCache,
    raw_keyboard: RawKeyboardMonitor,
    work_area: WorkArea,
    x: f32,
    y: f32,
    scale: f32,
    dpi_scale: f32,
    click_through: bool,
    pointer: PointerState,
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
            work_area,
            x,
            y,
            scale: scale.clamp(0.75, 1.5),
            dpi_scale,
            click_through,
            pointer: PointerState::Idle,
            bubble: Some("双熊共用键盘已就绪，开始打字吧~".to_string()),
            bubble_remaining: 3.0,
            elapsed: 0.0,
            last_tick: Instant::now(),
        };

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

    pub fn set_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        let prev_w = DUO_TYPING_BASE_W * self.scale;
        let prev_center_x = self.x + prev_w * 0.5;
        self.scale = scale.clamp(0.75, 1.5);
        let new_w = (DUO_TYPING_BASE_W * self.scale).round();
        let new_h = (DUO_TYPING_BASE_H * self.scale).round();
        let max_x = (self.work_area.right() - new_w).max(self.work_area.left);
        self.x = (prev_center_x - new_w * 0.5).clamp(self.work_area.left, max_x);
        self.y = self.work_area.bottom() - new_h + (6.0 * self.scale).round();

        window.resize(size(px(new_w), px(new_h)));
        if let Some(handle) = self.native_handle {
            let (area, dpi) = platform::work_area_for_window(handle);
            self.work_area = area;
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
        self.work_area = work_area;
        let w = (DUO_TYPING_BASE_W * self.scale).round();
        let h = (DUO_TYPING_BASE_H * self.scale).round();
        self.x = (work_area.right() - w - 24.0).max(work_area.left + 16.0);
        self.y = work_area.bottom() - h + (6.0 * self.scale).round();
        if let Some(handle) = self.native_handle {
            let (_, dpi) = platform::work_area_for_window(handle);
            self.dpi_scale = dpi;
            platform::move_window_logical(handle, self.x, self.y, dpi, true);
        }
        self.show_bubble("已回到任务栏上方 ✓", 2.0, cx);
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
            };
        } else {
            self.show_bubble("双熊加油打字中♡", 2.0, cx);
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
        cx.defer(state::open_or_focus_companion);
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;
        self.elapsed += dt;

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
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                    self.bubble = Some("一起码字效率翻倍♡".to_string());
                    self.bubble_remaining = 2.0;
                    cx.defer(state::record_pat);
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / self.dpi_scale.max(0.5);
                    let dy = (cur.y - start_cursor.y) as f32 / self.dpi_scale.max(0.5);
                    if (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD_LOGICAL {
                        self.pointer = PointerState::Dragging {
                            start_cursor,
                            start_x,
                            start_y,
                        };
                        self.x = start_x + dx;
                        self.y = start_y + dy;
                        if let Some(handle) = self.native_handle {
                            platform::move_window_logical(
                                handle,
                                self.x,
                                self.y,
                                self.dpi_scale,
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
            } => {
                if !platform::is_left_mouse_down() {
                    self.pointer = PointerState::Idle;
                } else if let Some(cur) = platform::cursor_pos_physical() {
                    let dx = (cur.x - start_cursor.x) as f32 / self.dpi_scale.max(0.5);
                    let dy = (cur.y - start_cursor.y) as f32 / self.dpi_scale.max(0.5);
                    self.x = start_x + dx;
                    self.y = start_y + dy;
                    if let Some(handle) = self.native_handle {
                        platform::move_window_logical(
                            handle,
                            self.x,
                            self.y,
                            self.dpi_scale,
                            false,
                        );
                    }
                }
            }
        }

        cx.notify();
    }
}

impl Render for DuoTypingOverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.raw_keyboard.snapshot();
        let frame_image = self
            .sprites
            .duo_typing_clip(snap.duo_clip)
            .map(|clip| clip.frame(snap.duo_frame, Facing::Right));

        let sprite_w = (264.0 * self.scale).round();
        let sprite_h = (176.0 * self.scale).round();
        let kb_w = (292.0 * self.scale).round();

        // 随真实击键脉冲微弹，狂飙爆汗档叠加高频轻微颤动
        let press_dip = snap.press_pulse * 2.4 * self.scale;
        let sweat_shake = if snap.tier == TypingTier::Sweat {
            (self.elapsed * 44.0).sin() * 1.9 * self.scale
        } else {
            0.0
        };
        let breath_h = if snap.tier == TypingTier::Idle {
            (self.elapsed * 2.6).sin() * 1.4
        } else {
            0.0
        };

        let opacity = if self.click_through { 0.74 } else { 1.0 };

        div()
            .id("duo-typing-overlay")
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
                    .opacity(opacity)
                    .flex()
                    .flex_col()
                    .items_center()
                    .pb(px(4.0))
                    // 上层：双熊正面打字与流汗原画（底部微微贴近键盘上沿）
                    .when_some(frame_image, |col, image| {
                        col.child(
                            div()
                                .w(px(sprite_w))
                                .h(px((sprite_h + breath_h).max(80.0)))
                                .ml(px(sweat_shake))
                                .mb(px((-14.0 * self.scale + press_dip).min(0.0)))
                                .flex()
                                .items_end()
                                .justify_center()
                                .child(img(image).size_full().object_fit(ObjectFit::Contain)),
                        )
                    })
                    // 下层：宽版 60% 实体机械键盘（真实键帽实时同步亮灯）
                    .child(render_mini_keyboard(&snap, kb_w, true)),
            )
            .when_some(self.bubble.clone(), |root, text| {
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
                                .py(px(3.5))
                                .rounded_full()
                                .bg(rgb(0xFFF5E9))
                                .border_1()
                                .border_color(rgb(0xD5AF96))
                                .shadow_sm()
                                .font_family("Microsoft YaHei UI")
                                .text_size(px(11.5))
                                .line_height(px(15.0))
                                .text_color(rgb(0x3C2922))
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
