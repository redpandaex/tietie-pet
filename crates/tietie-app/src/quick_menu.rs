//! 桌面右键极简悬浮微菜单（不依赖主伴生面板，直接在桌宠旁一键完成全部高频控制）。
//!
//! - 右键任意桌宠浮窗在光标附近弹出，自动贴合当前显示器工作区边界；
//! - 零冗余小字说明：仅保留键盘、角色、尺寸、快捷互动、核心开关与复位/详情/退出；
//! - 点击菜单外失焦或按 `Esc` 立即自动收起。

use std::time::{Duration, Instant};

use gpui::{
    BoxShadow, Context, FocusHandle, FontWeight, KeyDownEvent, Subscription, Window, div,
    prelude::*, px, rgb, rgba,
};
use tietie_core::{DisplayMode, SnackKind, TypingMode};

use crate::state::{self, AppState};

pub const QUICK_MENU_W: f32 = 244.0;
pub const QUICK_MENU_H: f32 = 336.0;

const BG_CARD: u32 = 0xFFFCF8;
const BORDER_CARD: u32 = 0xE6D7C9;
const DIVIDER: u32 = 0xEFE3D8;
const INK_PRIMARY: u32 = 0x3C2922;
const INK_SECONDARY: u32 = 0x7E6659;
const ACCENT: u32 = 0x9B4937;
const BG_SELECTED: u32 = 0xF6DDD0;
const BORDER_SELECTED: u32 = 0xC88A74;
const BG_HOVER: u32 = 0xF7ECE2;
const TRACK_BG: u32 = 0xF2E7DC;
const TRACK_BORDER: u32 = 0xE5D5C6;
const QUIT_INK: u32 = 0x99423E;
const QUIT_HOVER: u32 = 0xF7DDDA;

pub struct QuickMenuView {
    focus_handle: FocusHandle,
    opened_at: Instant,
    was_ever_active: bool,
    _activation_sub: Subscription,
}

impl QuickMenuView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let was_ever_active = window.is_window_active();

        let activation_sub = cx.observe_window_activation(window, |view, window, cx| {
            if window.is_window_active() {
                view.was_ever_active = true;
            } else if view.was_ever_active || view.opened_at.elapsed() >= Duration::from_millis(160)
            {
                cx.defer(state::close_quick_menu);
            }
        });

        Self {
            focus_handle,
            opened_at: Instant::now(),
            was_ever_active,
            _activation_sub: activation_sub,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.defer(state::close_quick_menu);
        }
    }
}

impl Render for QuickMenuView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (prefs, reminders) = {
            let app = cx.global::<AppState>();
            (app.save.preferences.clone(), app.reminders)
        };

        let typing_mode = prefs.typing_mode;
        let typing_sweat_secs = prefs.typing_sweat_secs;
        let display_mode = prefs.display_mode;
        let scale = prefs.scale;
        let click_through = prefs.click_through;
        let patrol_enabled = prefs.patrol_enabled;
        let pomodoro_text = if reminders.pomodoro_running {
            format_mm_ss(reminders.pomodoro_remaining_secs)
        } else {
            "开始".to_string()
        };

        div()
            .id("pet-quick-menu-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .p(px(10.0))
            .font_family("Microsoft YaHei UI")
            .text_color(rgb(INK_PRIMARY))
            .child(
                div()
                    .size_full()
                    .px(px(10.0))
                    .py(px(9.0))
                    .rounded(px(14.0))
                    .rounded_smoothing(0.6)
                    .bg(rgb(BG_CARD))
                    .border_1()
                    .border_color(rgb(BORDER_CARD))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(6.0), rgba(0x3C292226))
                            .blur_radius(px(14.0))
                            .spread_radius(px(0.0)),
                        BoxShadow::new(px(0.0), px(1.5), rgba(0x3C292214))
                            .blur_radius(px(3.0))
                            .spread_radius(px(0.0)),
                    ])
                    .flex()
                    .flex_col()
                    .justify_between()
                    // 1. 键盘同步
                    .child(inline_segment_row(
                        "键盘",
                        div()
                            .flex_1()
                            .h(px(28.0))
                            .p(px(2.0))
                            .gap(px(2.0))
                            .rounded(px(8.5))
                            .bg(rgb(TRACK_BG))
                            .border_1()
                            .border_color(rgb(TRACK_BORDER))
                            .flex()
                            .child(segment_btn(
                                "qm-typing-off",
                                "关",
                                typing_mode == TypingMode::Off,
                                |cx| state::set_typing_mode(TypingMode::Off, cx),
                            ))
                            .child(segment_btn(
                                "qm-typing-solo",
                                "单熊",
                                typing_mode == TypingMode::Solo,
                                |cx| state::set_typing_mode(TypingMode::Solo, cx),
                            ))
                            .child(segment_btn(
                                "qm-typing-duo",
                                "双熊",
                                typing_mode == TypingMode::DuoShared,
                                |cx| state::set_typing_mode(TypingMode::DuoShared, cx),
                            )),
                    ))
                    // 2. 显示角色
                    .child(inline_segment_row(
                        "角色",
                        div()
                            .flex_1()
                            .h(px(28.0))
                            .p(px(2.0))
                            .gap(px(2.0))
                            .rounded(px(8.5))
                            .bg(rgb(TRACK_BG))
                            .border_1()
                            .border_color(rgb(TRACK_BORDER))
                            .flex()
                            .child(segment_btn(
                                "qm-mode-dual",
                                "双熊",
                                display_mode == DisplayMode::Dual,
                                |cx| state::set_display_mode(DisplayMode::Dual, cx),
                            ))
                            .child(segment_btn(
                                "qm-mode-yier",
                                "一二",
                                display_mode == DisplayMode::YierOnly,
                                |cx| state::set_display_mode(DisplayMode::YierOnly, cx),
                            ))
                            .child(segment_btn(
                                "qm-mode-bubu",
                                "布布",
                                display_mode == DisplayMode::BubuOnly,
                                |cx| state::set_display_mode(DisplayMode::BubuOnly, cx),
                            )),
                    ))
                    // 3. 宠物缩放
                    .child(inline_segment_row(
                        "尺寸",
                        div()
                            .flex_1()
                            .h(px(26.0))
                            .p(px(2.0))
                            .gap(px(2.0))
                            .rounded(px(8.0))
                            .bg(rgb(TRACK_BG))
                            .border_1()
                            .border_color(rgb(TRACK_BORDER))
                            .flex()
                            .child(scale_chip("qm-s75", "75", 0.75, scale))
                            .child(scale_chip("qm-s100", "100", 1.0, scale))
                            .child(scale_chip("qm-s125", "125", 1.25, scale))
                            .child(scale_chip("qm-s150", "150", 1.5, scale)),
                    ))
                    // 4. 流汗时长（免面板一键调节）
                    .child(inline_segment_row(
                        "流汗",
                        div()
                            .flex_1()
                            .h(px(26.0))
                            .p(px(2.0))
                            .gap(px(2.0))
                            .rounded(px(8.0))
                            .bg(rgb(TRACK_BG))
                            .border_1()
                            .border_color(rgb(TRACK_BORDER))
                            .flex()
                            .child(sweat_chip("qm-sw15", "15s", 15, typing_sweat_secs))
                            .child(sweat_chip("qm-sw30", "30s", 30, typing_sweat_secs))
                            .child(sweat_chip("qm-sw60", "60s", 60, typing_sweat_secs))
                            .child(sweat_chip("qm-sw0", "关", 0, typing_sweat_secs)),
                    ))
                    .child(divider())
                    // 4. 快捷互动（点完即响应并收起）
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .gap(px(5.0))
                            .child(action_chip("qm-tea", "奶茶", |cx| {
                                state::close_quick_menu(cx);
                                state::feed_snack_kind(SnackKind::MilkTea, cx);
                            }))
                            .child(action_chip("qm-cake", "蛋糕", |cx| {
                                state::close_quick_menu(cx);
                                state::feed_snack_kind(SnackKind::StrawberryCake, cx);
                            }))
                            .child(action_chip("qm-hug", "抱抱", |cx| {
                                state::close_quick_menu(cx);
                                state::trigger_duo_hug(cx);
                            })),
                    )
                    .child(divider())
                    // 5. 高频开关与番茄钟
                    .child(toggle_row("qm-through", "鼠标穿透", click_through, |cx| {
                        let next = !cx.global::<AppState>().save.preferences.click_through;
                        state::set_click_through(next, cx);
                        if next {
                            state::close_quick_menu(cx);
                        }
                    }))
                    .child(toggle_row("qm-patrol", "自由漫步", patrol_enabled, |cx| {
                        let next = !cx.global::<AppState>().save.preferences.patrol_enabled;
                        state::set_patrol_enabled(next, cx);
                    }))
                    .child(
                        div()
                            .id("qm-pomodoro")
                            .w_full()
                            .h(px(26.0))
                            .px(px(6.0))
                            .rounded(px(7.5))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .hover(|s| s.bg(rgb(BG_HOVER)))
                            .on_click(|_, _, cx| cx.defer(state::toggle_pomodoro))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(INK_PRIMARY))
                                    .child("番茄钟"),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded_full()
                                    .bg(rgb(if reminders.pomodoro_running {
                                        BG_SELECTED
                                    } else {
                                        TRACK_BG
                                    }))
                                    .font_family(if reminders.pomodoro_running {
                                        "Consolas"
                                    } else {
                                        "Microsoft YaHei UI"
                                    })
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if reminders.pomodoro_running {
                                        ACCENT
                                    } else {
                                        INK_SECONDARY
                                    }))
                                    .child(pomodoro_text),
                            ),
                    )
                    .child(divider())
                    // 6. 底部工具行：复位 / 面板 / 退出
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .gap(px(4.0))
                            .child(footer_btn("qm-reset", "复位", INK_SECONDARY, BG_HOVER, |cx| {
                                state::close_quick_menu(cx);
                                state::reset_positions(cx);
                            }))
                            .child(footer_btn("qm-panel", "面板", INK_PRIMARY, BG_HOVER, |cx| {
                                state::close_quick_menu(cx);
                                state::open_or_focus_companion(cx);
                            }))
                            .child(footer_btn("qm-quit", "退出", QUIT_INK, QUIT_HOVER, |cx| {
                                state::close_quick_menu(cx);
                                state::quit_app(cx);
                            })),
                    ),
            )
    }
}

fn inline_segment_row(label: &'static str, control: impl IntoElement) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(7.0))
        .child(
            div()
                .w(px(28.0))
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(INK_SECONDARY))
                .child(label),
        )
        .child(control)
}

fn segment_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h_full()
        .rounded(px(6.5))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(rgb(if active { BG_CARD } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if active { BORDER_SELECTED } else { TRACK_BG }))
        .text_color(rgb(if active { ACCENT } else { INK_SECONDARY }))
        .hover(move |s| s.bg(rgb(if active { BG_CARD } else { BG_HOVER })))
        .on_click(move |_, _, cx| cx.defer(on_click))
        .child(label)
}

fn scale_chip(
    id: &'static str,
    label: &'static str,
    target_scale: f32,
    current_scale: f32,
) -> impl IntoElement {
    let active = (current_scale - target_scale).abs() < 0.05;
    div()
        .id(id)
        .flex_1()
        .h_full()
        .rounded(px(6.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .font_family("Consolas")
        .text_size(px(11.0))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(rgb(if active { BG_CARD } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if active { BORDER_SELECTED } else { TRACK_BG }))
        .text_color(rgb(if active { ACCENT } else { INK_SECONDARY }))
        .hover(move |s| s.bg(rgb(if active { BG_CARD } else { BG_HOVER })))
        .on_click(move |_, _, cx| cx.defer(move |cx| state::set_pet_scale(target_scale, cx)))
        .child(label)
}

fn sweat_chip(
    id: &'static str,
    label: &'static str,
    target_secs: u32,
    current_secs: u32,
) -> impl IntoElement {
    let active = current_secs == target_secs;
    div()
        .id(id)
        .flex_1()
        .h_full()
        .rounded(px(6.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .font_family(if target_secs == 0 {
            "Microsoft YaHei UI"
        } else {
            "Consolas"
        })
        .text_size(px(11.0))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(rgb(if active { BG_CARD } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if active { BORDER_SELECTED } else { TRACK_BG }))
        .text_color(rgb(if active { ACCENT } else { INK_SECONDARY }))
        .hover(move |s| s.bg(rgb(if active { BG_CARD } else { BG_HOVER })))
        .on_click(move |_, _, cx| cx.defer(move |cx| state::set_typing_sweat_secs(target_secs, cx)))
        .child(label)
}

fn action_chip(
    id: &'static str,
    label: &'static str,
    on_click: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(28.0))
        .rounded(px(8.0))
        .bg(rgb(TRACK_BG))
        .border_1()
        .border_color(rgb(TRACK_BORDER))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(INK_PRIMARY))
        .hover(|s| s.bg(rgb(BG_SELECTED)).border_color(rgb(BORDER_SELECTED)))
        .on_click(move |_, _, cx| cx.defer(on_click))
        .child(label)
}

fn toggle_row(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    on_click: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .h(px(26.0))
        .px(px(6.0))
        .rounded(px(7.5))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .hover(|s| s.bg(rgb(BG_HOVER)))
        .on_click(move |_, _, cx| cx.defer(on_click))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(INK_PRIMARY))
                .child(label),
        )
        .child(mini_switch(enabled))
}

fn mini_switch(enabled: bool) -> impl IntoElement {
    div()
        .w(px(30.0))
        .h(px(16.0))
        .px(px(2.0))
        .rounded_full()
        .bg(rgb(if enabled { ACCENT } else { TRACK_BORDER }))
        .flex()
        .items_center()
        .when(enabled, |el| el.justify_end())
        .when(!enabled, |el| el.justify_start())
        .child(div().size(px(12.0)).rounded_full().bg(rgb(BG_CARD)))
}

fn footer_btn(
    id: &'static str,
    label: &'static str,
    ink: u32,
    hover_bg: u32,
    on_click: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(26.0))
        .rounded(px(7.5))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(ink))
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_click(move |_, _, cx| cx.defer(on_click))
        .child(label)
}

fn divider() -> impl IntoElement {
    div().w_full().h(px(1.0)).bg(rgb(DIVIDER))
}

fn format_mm_ss(total_secs: u32) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}
