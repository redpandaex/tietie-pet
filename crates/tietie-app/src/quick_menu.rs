//! 桌面右键极简悬浮微菜单（不依赖主伴生面板，直接在桌宠旁一键完成全部高频控制）。
//!
//! - 右键任意桌宠浮窗在光标附近弹出，自动贴合当前显示器工作区边界；
//! - 首页提供陪伴互动，设置页调整键盘、角色、大小和流汗时长；
//! - 点击菜单外失焦或按 `Esc` 立即自动收起。

use std::time::{Duration, Instant};

use gpui_kit::{
    BoxShadow, Context, FocusHandle, FontWeight, KeyDownEvent, ObjectFit, Subscription, Window,
    div, img, prelude::*, px, rgb, rgba, svg,
};
use tietie_core::{BearKind, DisplayMode, KeyboardFacing, PackId, SnackKind, TypingMode};
use tietie_memory::PetPreferences;

use crate::play;
use crate::pocket;
use crate::sprites::SpriteCache;
use crate::state::{self, AppState, ReminderRuntime};

pub const QUICK_MENU_W: f32 = 252.0;
pub const QUICK_MENU_H: f32 = 316.0;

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
    settings_open: bool,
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
                let id = window.window_handle().window_id();
                cx.defer(move |cx| {
                    // 上一轮弹窗的失焦事件可能晚于下一轮菜单的打开。
                    if let Some(menu) = cx.global::<AppState>().quick_menu
                        && menu.window_id() == id
                        && menu
                            .update(cx, |_, window, _| !window.is_window_active())
                            .unwrap_or(false)
                    {
                        state::close_quick_menu(cx);
                    }
                });
            }
        });

        Self {
            focus_handle,
            settings_open: false,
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

const PAW_SVG: &[u8] = include_bytes!("../../../assets/icons/paw.svg");
const HEART_SVG: &[u8] = include_bytes!("../../../assets/icons/heart.svg");

impl Render for QuickMenuView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = cx.global::<AppState>();
        let prefs = &app.save.preferences;
        let mut heading = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD);
        let body = if self.settings_open {
            heading = heading
                .child(icon_svg(PAW_SVG, ACCENT, 16.0))
                .child("桌宠设置");
            settings_page(prefs).into_any_element()
        } else {
            let pack = prefs.active_pack;
            let eff_mode = pack.effective_display_mode(prefs.display_mode);
            for kind in [BearKind::Yier, BearKind::Bubu] {
                if pack.shows(eff_mode, kind) {
                    heading = heading.child(mini_portrait(app.sprites.portrait(kind), 25.0));
                }
            }
            heading = heading.child(pack.display_mode_title(eff_mode));
            interaction_page(
                prefs,
                app.reminders,
                app.duo_overlay.is_some(),
                app.play.hiding(),
                &app.sprites,
            )
            .into_any_element()
        };
        let settings_open = self.settings_open;

        div()
            .id("pet-quick-menu-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .p(px(8.0))
            .font_family("Microsoft YaHei UI")
            .text_color(rgb(INK_PRIMARY))
            .child(
                div()
                    .size_full()
                    .px(px(10.0))
                    .py(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .rounded(px(14.0))
                    .bg(rgb(BG_CARD))
                    .border_1()
                    .border_color(rgb(BORDER_CARD))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(2.0), rgba(0x3C292225).into())
                            .blur_radius(px(7.0)),
                    ])
                    .child(
                        div()
                            .w_full()
                            .h(px(28.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading)
                            .child(
                                div()
                                    .id("qm-page")
                                    .h(px(24.0))
                                    .px(px(7.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .text_color(rgb(ACCENT))
                                    .hover(|s| s.bg(rgb(BG_HOVER)))
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.settings_open = !view.settings_open;
                                        cx.notify();
                                    }))
                                    .child(if settings_open {
                                        "‹ 返回"
                                    } else {
                                        "设置 ›"
                                    }),
                            ),
                    )
                    .child(body),
            )
    }
}

fn interaction_page(
    prefs: &PetPreferences,
    reminders: ReminderRuntime,
    duo_active: bool,
    hiding: bool,
    sprites: &SpriteCache,
) -> impl IntoElement {
    let pack = prefs.active_pack;
    let eff_mode = pack.effective_display_mode(prefs.display_mode);
    let can_hug = !pack.is_solo() && eff_mode == DisplayMode::Dual && !duo_active;
    let can_hide = !pack.is_solo() && eff_mode.shows(BearKind::Yier) && !prefs.click_through;
    div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(5.0))
                .child(interaction_btn(
                    "qm-pat",
                    "摸摸头",
                    icon_svg(PAW_SVG, ACCENT, 15.0),
                    !can_hug,
                    state::pat_visible_bears,
                ))
                .when(can_hug, |row| {
                    row.child(interaction_btn(
                        "qm-hug",
                        "抱抱",
                        icon_svg(HEART_SVG, ACCENT, 15.0),
                        true,
                        state::trigger_duo_hug,
                    ))
                }),
        )
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(5.0))
                .child(snack_chip("qm-tea", "奶茶", SnackKind::MilkTea, sprites))
                .child(snack_chip(
                    "qm-cake",
                    "蛋糕",
                    SnackKind::StrawberryCake,
                    sprites,
                ))
                .child(snack_chip(
                    "qm-melon",
                    "西瓜",
                    SnackKind::Watermelon,
                    sprites,
                )),
        )
        .child(divider())
        .child(toggle_row(
            "qm-through",
            "鼠标穿透",
            prefs.click_through,
            |cx| {
                let next = !cx.global::<AppState>().save.preferences.click_through;
                if next {
                    state::close_quick_menu(cx);
                }
                state::set_click_through(next, cx);
            },
        ))
        .child(toggle_row(
            "qm-patrol",
            "自由漫步",
            prefs.patrol_enabled,
            |cx| {
                let next = !cx.global::<AppState>().save.preferences.patrol_enabled;
                state::set_patrol_enabled(next, cx);
            },
        ))
        .child(pomodoro_row(reminders, prefs.pomodoro_mins))
        .child(divider())
        .child(
            div()
                .flex()
                .gap(px(2.0))
                .child(footer_btn("qm-break", "摸鱼", ACCENT, BG_HOVER, |cx| {
                    state::close_quick_menu(cx);
                    play::start_phone(cx);
                }))
                .child(footer_btn("qm-nap", "小睡", ACCENT, BG_HOVER, |cx| {
                    state::close_quick_menu(cx);
                    play::start_nap(cx);
                }))
                .when(can_hide, |row| {
                    row.child(footer_btn(
                        "qm-hide",
                        if hiding { "叫回来" } else { "捉迷藏" },
                        ACCENT,
                        BG_HOVER,
                        |cx| {
                            state::close_quick_menu(cx);
                            play::toggle_hide(cx);
                        },
                    ))
                })
                .child(footer_btn(
                    "qm-pocket",
                    "随身兜",
                    ACCENT,
                    BG_HOVER,
                    |cx| {
                        state::close_quick_menu(cx);
                        pocket::toggle_pocket_window(cx);
                    },
                ))
                .child(footer_btn(
                    "qm-panel",
                    "面板",
                    INK_SECONDARY,
                    BG_HOVER,
                    state::open_or_focus_companion,
                )),
        )
}

fn settings_page(prefs: &PetPreferences) -> impl IntoElement {
    let pack = prefs.active_pack;
    let solo = pack.is_solo();
    let eff_mode = pack.effective_display_mode(prefs.display_mode);
    let eff_typing = pack.effective_typing_mode(prefs.typing_mode);
    let typing_items: Vec<(&'static str, &'static str, TypingMode)> = if solo {
        vec![
            ("qm-typing-off", "关闭", TypingMode::Off),
            ("qm-typing-solo", "单宠键盘", TypingMode::Solo),
        ]
    } else {
        vec![
            ("qm-typing-off", "关", TypingMode::Off),
            ("qm-typing-solo", "单宠", TypingMode::Solo),
            ("qm-typing-duo", "双宠", TypingMode::DuoShared),
        ]
    };

    div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .justify_between()
        .child(inline_segment_row(
            "形象",
            settings_track().children(
                [
                    ("qm-pk-yb", "一二", PackId::YierBubu),
                    ("qm-pk-ll", "噜噜", PackId::LuluLumei),
                    ("qm-pk-nl", "奶龙", PackId::Nailong),
                    ("qm-pk-mt", "小狗", PackId::Maltese),
                ]
                .map(|(id, label, p)| {
                    segment_btn(id, label, pack == p, move |cx| {
                        state::set_active_pack(p, cx)
                    })
                }),
            ),
        ))
        .child(inline_segment_row(
            "键盘",
            settings_track().children(typing_items.into_iter().map(|(id, label, mode)| {
                segment_btn(id, label, mode == eff_typing, move |cx| {
                    state::set_typing_mode(mode, cx)
                })
            })),
        ))
        .child(inline_segment_row(
            "朝向",
            keyboard_facing_selector(prefs.keyboard_facing),
        ))
        .when(!solo, |col| {
            col.child(inline_segment_row(
                "显示",
                settings_track().children(
                    [
                        ("qm-mode-dual", pack.mode_short_label(DisplayMode::Dual), DisplayMode::Dual),
                        (
                            "qm-mode-yier",
                            pack.mode_short_label(DisplayMode::YierOnly),
                            DisplayMode::YierOnly,
                        ),
                        (
                            "qm-mode-bubu",
                            pack.mode_short_label(DisplayMode::BubuOnly),
                            DisplayMode::BubuOnly,
                        ),
                    ]
                    .map(|(id, label, mode)| {
                        segment_btn(id, label, mode == eff_mode, move |cx| {
                            state::set_display_mode(mode, cx)
                        })
                    }),
                ),
            ))
        })
        .child(inline_segment_row(
            "尺寸",
            settings_track().children(
                [
                    ("qm-s75", "75%", 0.75),
                    ("qm-s100", "100%", 1.0),
                    ("qm-s125", "125%", 1.25),
                    ("qm-s150", "150%", 1.5),
                ]
                .map(|(id, label, scale)| {
                    segment_btn(id, label, (prefs.scale - scale).abs() < 0.05, move |cx| {
                        state::set_pet_scale(scale, cx)
                    })
                }),
            ),
        ))
        .child(inline_segment_row(
            "流汗",
            settings_track().children(
                [
                    ("qm-sw15", "15s", 15),
                    ("qm-sw30", "30s", 30),
                    ("qm-sw60", "60s", 60),
                    ("qm-sw0", "关", 0),
                ]
                .map(|(id, label, secs)| {
                    segment_btn(id, label, prefs.typing_sweat_secs == secs, move |cx| {
                        state::set_typing_sweat_secs(secs, cx)
                    })
                }),
            ),
        ))
        .child(toggle_row(
            "qm-music",
            "音乐踩点律动",
            prefs.music_groove_enabled,
            |cx| {
                let next = !cx.global::<AppState>().save.preferences.music_groove_enabled;
                state::set_music_groove_enabled(next, cx);
            },
        ))
        .child(toggle_row(
            "qm-env",
            "桌面环境共鸣",
            prefs.env_awareness_enabled,
            |cx| {
                let next = !cx.global::<AppState>().save.preferences.env_awareness_enabled;
                state::set_env_awareness_enabled(next, cx);
            },
        ))
        .child(divider())
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(4.0))
                .child(footer_btn(
                    "qm-reset",
                    "复位",
                    INK_SECONDARY,
                    BG_HOVER,
                    |cx| {
                        state::close_quick_menu(cx);
                        state::reset_positions(cx);
                    },
                ))
                .child(footer_btn(
                    "qm-quit",
                    "退出",
                    QUIT_INK,
                    QUIT_HOVER,
                    state::quit_app,
                )),
        )
}

pub fn keyboard_facing_selector(current: KeyboardFacing) -> impl IntoElement {
    settings_track().children(
        [
            ("face-bear", "朝小熊", KeyboardFacing::Bear),
            ("face-viewer", "朝我", KeyboardFacing::Viewer),
        ]
        .map(|(id, label, facing)| {
            segment_btn(id, label, current == facing, move |cx| {
                state::set_keyboard_facing(facing, cx)
            })
        }),
    )
}

fn settings_track() -> gpui_kit::Div {
    div()
        .flex_1()
        .h(px(27.0))
        .flex()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(8.0))
        .bg(rgb(TRACK_BG))
        .border_1()
        .border_color(rgb(TRACK_BORDER))
}

fn mini_portrait(image: std::sync::Arc<gpui_kit::RenderImage>, size: f32) -> impl IntoElement {
    img(image)
        .size(px(size))
        .object_fit(ObjectFit::Contain)
        .flex_shrink_0()
}

fn icon_svg(bytes: &'static [u8], color: u32, size: f32) -> impl IntoElement {
    svg()
        .data(bytes)
        .text_color(rgb(color))
        .size(px(size))
        .flex_shrink_0()
}

fn interaction_btn(
    id: &'static str,
    label: &'static str,
    icon: impl IntoElement,
    highlighted: bool,
    on_click: fn(&mut gpui_kit::App),
) -> impl IntoElement {
    let (bg, border) = if highlighted {
        (BG_SELECTED, BORDER_SELECTED)
    } else {
        (BG_CARD, BORDER_CARD)
    };

    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .h(px(30.0))
        .px(px(8.0))
        .rounded(px(9.0))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(BG_HOVER)).border_color(rgb(BORDER_SELECTED)))
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| {
                state::close_quick_menu(cx);
                on_click(cx);
            })
        })
        .child(icon)
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(INK_PRIMARY))
                .whitespace_nowrap()
                .child(label),
        )
}

fn pomodoro_row(reminders: ReminderRuntime, minutes: u32) -> impl IntoElement {
    let running = reminders.pomodoro_running;
    div()
        .id("qm-pomodoro")
        .w_full()
        .h(px(26.0))
        .px(px(6.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BG_HOVER)))
        .on_click(|_, _, cx| cx.defer(state::toggle_pomodoro))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(INK_PRIMARY))
                        .whitespace_nowrap()
                        .child("番茄钟"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(if running {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(INK_SECONDARY))
                        .whitespace_nowrap()
                        .font_family("Consolas")
                        .child(format_mm_ss(reminders.pomodoro_remaining_secs)),
                ),
        )
        .child(
            div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(rgb(if running { BG_SELECTED } else { TRACK_BG }))
                .border_1()
                .border_color(rgb(if running {
                    BORDER_SELECTED
                } else {
                    TRACK_BORDER
                }))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if running { ACCENT } else { INK_PRIMARY }))
                .whitespace_nowrap()
                .child(reminders.pomodoro_action(minutes)),
        )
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
    on_click: impl Fn(&mut gpui_kit::App) + Copy + 'static,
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

fn snack_chip(
    id: &'static str,
    label: &'static str,
    snack: SnackKind,
    sprites: &SpriteCache,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(30.0))
        .rounded(px(8.0))
        .bg(rgb(BG_CARD))
        .border_1()
        .border_color(rgb(TRACK_BORDER))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(3.0))
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(INK_PRIMARY))
        .hover(|s| s.bg(rgb(BG_SELECTED)).border_color(rgb(BORDER_SELECTED)))
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| {
                state::close_quick_menu(cx);
                state::feed_snack_kind(snack, cx);
            })
        })
        .child(
            img(sprites.snack(snack))
                .size(px(20.0))
                .object_fit(ObjectFit::Contain),
        )
        .child(label)
}

fn toggle_row(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    on_click: fn(&mut gpui_kit::App),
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
    on_click: fn(&mut gpui_kit::App),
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
