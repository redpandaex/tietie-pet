//! 双熊贴贴合体演出浮窗（`duo/hug` 抱抱贴脸 & `duo/snack` 一起分草莓蛋糕）。
//!
//! 触发时临时隐藏两只单熊浮窗，在合并中点展示 60 FPS 轻柔摇曳的双熊专属画幅，
//! 演出结束后自动退场并让一二、布布开心散开继续陪伴。

use std::time::{Duration, Instant};

use gpui_kit::{
    Context, MouseButton, MouseDownEvent, ObjectFit, Window, div, img, prelude::*, px, rgb, rgba,
};
use tietie_assets::FramePlayer;
use tietie_core::{DuoSceneKind, Facing, SnackKind};

use crate::platform::NativeWindowHandle;
use crate::sprites::SpriteCache;
use crate::state;

const TICK_INTERVAL: Duration = Duration::from_millis(16);
const DUO_DURATION_SECS: f32 = 4.6;

pub struct DuoOverlayView {
    scene: DuoSceneKind,
    native_handle: Option<NativeWindowHandle>,
    sprites: SpriteCache,
    player: FramePlayer,
    click_through: bool,
    scale: f32,
    bubble: String,
    elapsed: f32,
    last_tick: Instant,
    finished: bool,
}

impl DuoOverlayView {
    pub fn new(
        scene: DuoSceneKind,
        native_handle: Option<NativeWindowHandle>,
        sprites: SpriteCache,
        scale: f32,
        click_through: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let bubble = sprites.pack.duo_bubble_text(scene).to_string();
        let view = Self {
            scene,
            native_handle,
            sprites,
            player: FramePlayer::new(scene.clip_key()),
            click_through,
            scale: scale.clamp(0.75, 1.5),
            bubble,
            elapsed: 0.0,
            last_tick: Instant::now(),
            finished: false,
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
        self.trigger_pat_reaction(cx);
        cx.defer(state::record_pat);
    }

    pub fn trigger_pat_reaction(&mut self, cx: &mut Context<Self>) {
        self.bubble = match self.scene {
            DuoSceneKind::Hug => "贴贴能量 +100%！".to_string(),
            DuoSceneKind::SnackShare => "甜甜草莓双倍治愈~".to_string(),
            DuoSceneKind::Dance => "♪ 一起踩点摇摆最开心！".to_string(),
        };
        cx.notify();
    }

    pub fn trigger_snack_reaction(&mut self, snack: SnackKind, cx: &mut Context<Self>) {
        self.bubble = match snack {
            SnackKind::MilkTea => "一人一口，珍珠留给你。",
            SnackKind::StrawberryCake => "这颗草莓也分你一半。",
            SnackKind::Watermelon => "一起啃西瓜，咔嚓。",
        }
        .to_string();
        cx.notify();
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

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;
        self.elapsed += dt;

        if let Some(clip) = self.sprites.duo_clip(self.scene) {
            if let Some(durations) = &clip.frame_durations {
                self.player
                    .advance_durations(dt, durations, clip.looping);
            } else {
                self.player.advance(dt, clip.fps, clip.len(), clip.looping);
            }
        }

        if self.elapsed >= DUO_DURATION_SECS && !self.finished {
            self.finished = true;
            cx.defer(state::finish_duo_scene);
        }

        cx.notify();
    }
}

impl Render for DuoOverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame_image = self
            .sprites
            .duo_clip(self.scene)
            .map(|clip| clip.frame(self.player.frame_index(), Facing::Right));

        // 60 FPS 温和呼吸与轻柔贴贴摇曳
        let sway_x = (self.elapsed * 4.2).sin() * 2.4;
        let breath = (self.elapsed * 3.0).sin();
        let bob_y = (self.elapsed * 4.2).cos().abs() * 2.2;
        let base_w = 248.0 * self.scale;
        let base_h = 166.0 * self.scale;
        let sprite_w = base_w * (1.0 - 0.014 * breath);
        let sprite_h = base_h * (1.0 + 0.016 * breath);
        let sprite_opacity = if self.click_through { 0.72 } else { 1.0 };

        div()
            .id("pet-overlay-duo")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_left_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .when_some(frame_image, |root, image| {
                root.child(
                    div()
                        .w(px(sprite_w))
                        .h(px(sprite_h))
                        .mb(px(2.0 + bob_y))
                        .ml(px(sway_x))
                        .opacity(sprite_opacity)
                        .flex()
                        .items_end()
                        .justify_center()
                        .child(img(image).size_full().object_fit(ObjectFit::Contain)),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(11.0))
                            .py(px(4.0))
                            .rounded_full()
                            .bg(rgba(0xFFF5E9F2))
                            .border_1()
                            .border_color(rgb(0xD5AF96))
                            .shadow_sm()
                            .font_family("Microsoft YaHei UI")
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(rgb(0x9B4937))
                            .child(self.bubble.clone()),
                    ),
            )
    }
}
