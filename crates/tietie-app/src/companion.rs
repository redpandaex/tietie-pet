//! 伴生面板（Companion Window）— 现代极简暖奶油双标签面板（零冗余说明小字）。
//!
//! - 常规操作优先由右键微菜单与系统托盘完成；面板专注呈现成长状态、番茄钟与轻提醒设置。
//! - Tab 1「陪伴」：双熊头卡 + 2×2 四维状态 + 快捷投喂与互动 + 键盘/角色/桌面开关。
//! - Tab 2「成长」：番茄钟 + 喝水提醒 + 性格与互动记录 + 羁绊里程碑 + 尺寸与静默偏好。

use gpui_kit::{
    BoxShadow, Context, FontWeight, ObjectFit, Svg, Window, WindowControlArea, div, img,
    prelude::*, px, rgb, rgba, svg,
};
use tietie_core::{BearKind, BondLevel, BondUnlock, DisplayMode, PackId, SnackKind, TypingMode};

use crate::pocket;
use crate::quick_menu::keyboard_facing_selector;
use crate::sprites::SpriteCache;
use crate::state::{self, AppState, ReminderRuntime};

const ICON_HEART: &[u8] = include_bytes!("../../../assets/icons/heart.svg");
const ICON_FULLNESS: &[u8] = include_bytes!("../../../assets/icons/fullness.svg");
const ICON_ENERGY: &[u8] = include_bytes!("../../../assets/icons/energy.svg");
const ICON_MOOD: &[u8] = include_bytes!("../../../assets/icons/mood.svg");
const ICON_FOCUS: &[u8] = include_bytes!("../../../assets/icons/focus.svg");
const ICON_CLICK_THROUGH: &[u8] = include_bytes!("../../../assets/icons/click_through.svg");
const ICON_PATROL: &[u8] = include_bytes!("../../../assets/icons/patrol.svg");
const ICON_RESET: &[u8] = include_bytes!("../../../assets/icons/reset.svg");
const ICON_QUIT: &[u8] = include_bytes!("../../../assets/icons/quit.svg");
const ICON_PAW: &[u8] = include_bytes!("../../../assets/icons/paw.svg");

const ICON_MINIMIZE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M3.8 8.2h8.4"/></svg>"#;
const ICON_CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M4.5 4.5 11.5 11.5M11.5 4.5 4.5 11.5"/></svg>"#;

// 现代极简暖奶油色板（窗口底色带轻度透明以透出 Win11 Mica 质感）
const BG_WINDOW_MICA: u32 = 0xF7F0E8DC;
const BG_TITLEBAR_MICA: u32 = 0xF7F0E8C6;
const BG_CARD: u32 = 0xFFFCF8;
const BG_CARD_FROST: u32 = 0xFFFCF8E6;
const BG_HERO_FROST: u32 = 0xFDF2E8EB;
const INK_PRIMARY: u32 = 0x3C2922;
const INK_SECONDARY: u32 = 0x7E6659;
const BORDER_SUBTLE: u32 = 0xE8DBD0;
const DIVIDER: u32 = 0xEFE3D8;
const ACCENT: u32 = 0x9B4937;
const ACCENT_HOVER: u32 = 0x843B2E;
const BG_SELECTED: u32 = 0xF6DDD0;
const BORDER_SELECTED: u32 = 0xC88A74;
const BG_HOVER: u32 = 0xF7ECE2;
const TRACK_BG: u32 = 0xEFE4D8;
const TRACK_BORDER: u32 = 0xE4D5C6;
const QUIT_INK: u32 = 0x99423E;
const QUIT_HOVER: u32 = 0xF7DDDA;
const UNLOCKED_DOT: u32 = 0x67804C;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompanionTab {
    Care,
    Growth,
}

pub struct CompanionView {
    tab: CompanionTab,
}

impl CompanionView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            tab: CompanionTab::Care,
        }
    }

    fn set_tab(&mut self, tab: CompanionTab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            cx.notify();
        }
    }
}

impl Render for CompanionView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = cx.global::<AppState>();
        let save = &app.save;
        let reminders = app.reminders;
        let app_icon = app.sprites.app_icon();

        let active_tab = self.tab;
        let click_through = save.preferences.click_through;
        let active_pack = save.preferences.active_pack;
        let pocket_count = app.pocket.len();
        let music = app.music_env.music_snapshot();
        let env = app.music_env.env_snapshot();

        let body = match active_tab {
            CompanionTab::Care => {
                render_care_tab(save, &app.sprites, app.duo_overlay.is_some()).into_any_element()
            }
            CompanionTab::Growth => {
                render_growth_tab(save, reminders, pocket_count, &music, env).into_any_element()
            }
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgba(BG_WINDOW_MICA))
            .text_color(rgb(INK_PRIMARY))
            .font_family("Microsoft YaHei UI")
            .child(render_custom_titlebar(
                app_icon,
                active_pack,
                reminders,
                click_through,
            ))
            .child(
                div()
                    .id("companion-tab-body")
                    .flex_1()
                    .w_full()
                    .overflow_y_scroll()
                    .px(px(16.0))
                    .pt(px(8.0))
                    .pb(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(34.0))
                            .p(px(3.0))
                            .gap(px(3.0))
                            .rounded(px(11.0))
                            .bg(rgb(TRACK_BG))
                            .border_1()
                            .border_color(rgb(TRACK_BORDER))
                            .flex()
                            .items_center()
                            .child(tab_pill(
                                "tab-care",
                                "陪伴",
                                active_tab == CompanionTab::Care,
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.set_tab(CompanionTab::Care, cx);
                                }),
                            ))
                            .child(tab_pill(
                                "tab-growth",
                                "成长",
                                active_tab == CompanionTab::Growth,
                                reminders.pomodoro_running,
                                cx.listener(|this, _, _, cx| {
                                    this.set_tab(CompanionTab::Growth, cx);
                                }),
                            )),
                    )
                    .child(body),
            )
    }
}

fn render_custom_titlebar(
    app_icon: Option<std::sync::Arc<gpui_kit::RenderImage>>,
    pack: PackId,
    reminders: ReminderRuntime,
    click_through: bool,
) -> impl IntoElement {
    let status_pill = if reminders.pomodoro_running {
        Some((
            format_mm_ss(reminders.pomodoro_remaining_secs),
            BG_SELECTED,
            BORDER_SELECTED,
            ACCENT,
            true,
        ))
    } else if click_through {
        Some((
            "穿透中".to_string(),
            QUIT_HOVER,
            BORDER_SELECTED,
            QUIT_INK,
            false,
        ))
    } else {
        None
    };

    div()
        .w_full()
        .h(px(40.0))
        .px(px(12.0))
        .bg(rgba(BG_TITLEBAR_MICA))
        .border_b_1()
        .border_color(rgb(DIVIDER))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .size(px(22.0))
                        .rounded_full()
                        .bg(rgb(BG_CARD))
                        .border_1()
                        .border_color(rgb(BORDER_SUBTLE))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when_some(app_icon, |slot, icon_img| {
                            slot.child(img(icon_img).size_full().object_fit(ObjectFit::Contain))
                        }),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK_PRIMARY))
                        .child(pack.title()),
                )
                .when_some(status_pill, |bar, (label, bg, border, ink, mono)| {
                    bar.child(
                        div()
                            .px(px(7.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(rgb(bg))
                            .border_1()
                            .border_color(rgb(border))
                            .font_family(if mono {
                                "Consolas"
                            } else {
                                "Microsoft YaHei UI"
                            })
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ink))
                            .child(label),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .child(
                    div()
                        .id("titlebar-minimize")
                        .w(px(28.0))
                        .h(px(26.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(rgb(TRACK_BG)))
                        .on_click(|_, window, _| window.minimize_window())
                        .child(svg().data(ICON_MINIMIZE).size(px(14.0)).text_color(rgb(INK_SECONDARY))),
                )
                .child(
                    div()
                        .id("titlebar-close")
                        .w(px(28.0))
                        .h(px(26.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(rgb(QUIT_HOVER)))
                        .on_click(|_, window, _| window.remove_window())
                        .child(svg().data(ICON_CLOSE).size(px(14.0)).text_color(rgb(QUIT_INK))),
                ),
        )
}

fn render_care_tab(
    save: &tietie_memory::SaveState,
    sprites: &SpriteCache,
    duo_active: bool,
) -> impl IntoElement {
    let growth = &save.growth;
    let prefs = &save.preferences;
    let pack = prefs.active_pack;
    let solo = pack.is_solo();
    let bond = growth.bond_level();
    let click_through = prefs.click_through;
    let patrol_enabled = prefs.patrol_enabled;
    let display_mode = pack.effective_display_mode(prefs.display_mode);
    let typing_mode = pack.effective_typing_mode(prefs.typing_mode);

    let mood_subtitle = if duo_active {
        "正在贴贴中~"
    } else if growth.stats.mood < 40.0 {
        "想要抱抱"
    } else if growth.stats.mood < 75.0 {
        "安静陪伴中"
    } else {
        "心情很好"
    };

    let (bond_fraction, bond_readout) = bond_progress(bond, growth.bond_exp);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(9.0))
        // 1. 极简 Hero 头卡（102px）
        .child(
            div()
                .w_full()
                .h(px(102.0))
                .px(px(14.0))
                .py(px(11.0))
                .rounded(px(16.0))
                .bg(rgba(BG_HERO_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .shadow(vec![
                    BoxShadow::new(px(0.0), px(2.0), rgba(0x3C29220D).into()).blur_radius(px(6.0)),
                ])
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .line_height(px(23.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(INK_PRIMARY))
                                        .child(pack.title()),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(rgb(INK_SECONDARY))
                                        .child(mood_subtitle),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(avatar_tile(
                                    sprites.portrait(BearKind::Yier),
                                    pack.avatar_tile_bg(BearKind::Yier),
                                ))
                                .when(!solo, |row| {
                                    row.child(avatar_tile(
                                        sprites.portrait(BearKind::Bubu),
                                        pack.avatar_tile_bg(BearKind::Bubu),
                                    ))
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(icon(ICON_HEART, ACCENT).size(px(13.0)))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(INK_PRIMARY))
                                                .child(bond.title()),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(11.0))
                                        .text_color(rgb(INK_SECONDARY))
                                        .child(bond_readout),
                                ),
                        )
                        .child(meter(bond_fraction, ACCENT, 5.0)),
                ),
        )
        // 2. 2×2 四维状态卡（103px）
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(
                    div()
                        .flex()
                        .gap(px(7.0))
                        .child(vital_card(
                            "饱食度",
                            growth.stats.fullness,
                            ICON_FULLNESS,
                            0xF7E6CA,
                            0x80521C,
                            0xAB723A,
                        ))
                        .child(vital_card(
                            "精力值",
                            growth.stats.energy,
                            ICON_ENERGY,
                            0xEDF0DF,
                            0x536342,
                            0x748248,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(7.0))
                        .child(vital_card(
                            "心情值",
                            growth.stats.mood,
                            ICON_MOOD,
                            0xF7E0D7,
                            0x8A473C,
                            0xAD6955,
                        ))
                        .child(vital_card(
                            "专注度",
                            growth.stats.focus,
                            ICON_FOCUS,
                            0xEEE3DA,
                            0x695045,
                            0x8F7366,
                        )),
                ),
        )
        // 3. 投喂与互动（76px，零角标零统计小字）
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(snack_button("snack-milk-tea", SnackKind::MilkTea, sprites))
                        .child(snack_button(
                            "snack-cake",
                            SnackKind::StrawberryCake,
                            sprites,
                        ))
                        .child(snack_button(
                            "snack-watermelon",
                            SnackKind::Watermelon,
                            sprites,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(secondary_action_button(
                            "care-pat",
                            "摸头",
                            ICON_PAW,
                            state::pat_visible_bears,
                        ))
                        .when(!solo && display_mode == DisplayMode::Dual && !duo_active, |row| {
                            row.child(secondary_action_button(
                                "care-duo-hug",
                                "贴贴抱抱",
                                ICON_HEART,
                                state::trigger_duo_hug,
                            ))
                        }),
                ),
        )
        // 4. 聚合桌面控制卡（形象 / 键盘 / 显示 / 穿透 / 漫步）
        .child(
            div()
                .w_full()
                .p(px(11.0))
                .rounded(px(15.0))
                .bg(rgba(BG_CARD_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(control_row(
                    "形象",
                    div()
                        .flex_1()
                        .h(px(32.0))
                        .p(px(2.5))
                        .gap(px(2.5))
                        .rounded(px(9.5))
                        .bg(rgb(TRACK_BG))
                        .border_1()
                        .border_color(rgb(TRACK_BORDER))
                        .flex()
                        .children(
                            [
                                ("pack-yier-bubu", "一二布布", PackId::YierBubu),
                                ("pack-lulu-lumei", "噜噜噜妹", PackId::LuluLumei),
                                ("pack-nailong", "奶龙", PackId::Nailong),
                                ("pack-maltese", "线条小狗", PackId::Maltese),
                            ]
                            .map(|(id, label, p)| {
                                track_segment(id, label, pack == p, 11.0, 7.0, false, move |cx| {
                                    state::set_active_pack(p, cx)
                                })
                            }),
                        ),
                ))
                .child(control_row(
                    "键盘",
                    div()
                        .flex_1()
                        .h(px(32.0))
                        .p(px(2.5))
                        .gap(px(2.5))
                        .rounded(px(9.5))
                        .bg(rgb(TRACK_BG))
                        .border_1()
                        .border_color(rgb(TRACK_BORDER))
                        .flex()
                        .children(if solo {
                            vec![
                                ("typing-off", "关闭", TypingMode::Off),
                                ("typing-solo", "单宠键盘", TypingMode::Solo),
                            ]
                        } else {
                            vec![
                                ("typing-off", "关闭", TypingMode::Off),
                                ("typing-solo", "单宠", TypingMode::Solo),
                                ("typing-duo", "双宠", TypingMode::DuoShared),
                            ]
                        }
                        .into_iter()
                        .map(|(id, label, mode)| {
                            track_segment(id, label, typing_mode == mode, 12.0, 7.0, false, move |cx| {
                                state::set_typing_mode(mode, cx)
                            })
                        })),
                ))
                .when(typing_mode.is_active(), |card| {
                    card.child(control_row("朝向", keyboard_facing_selector(prefs.keyboard_facing)))
                })
                .when(!solo, |card| {
                    card.child(control_row(
                        "显示",
                        div()
                            .flex_1()
                            .h(px(32.0))
                            .p(px(2.5))
                            .gap(px(2.5))
                            .rounded(px(9.5))
                            .bg(rgb(TRACK_BG))
                            .border_1()
                            .border_color(rgb(TRACK_BORDER))
                            .flex()
                            .children(
                                [
                                    (
                                        "mode-dual",
                                        pack.mode_short_label(DisplayMode::Dual),
                                        DisplayMode::Dual,
                                    ),
                                    (
                                        "mode-yier",
                                        pack.mode_short_label(DisplayMode::YierOnly),
                                        DisplayMode::YierOnly,
                                    ),
                                    (
                                        "mode-bubu",
                                        pack.mode_short_label(DisplayMode::BubuOnly),
                                        DisplayMode::BubuOnly,
                                    ),
                                ]
                                .map(|(id, label, mode)| {
                                    track_segment(
                                        id,
                                        label,
                                        display_mode == mode,
                                        12.0,
                                        7.0,
                                        false,
                                        move |cx| state::set_display_mode(mode, cx),
                                    )
                                }),
                            ),
                    ))
                })
                .child(div().w_full().h(px(1.0)).bg(rgb(DIVIDER)))
                .child(
                    div()
                        .flex()
                        .gap(px(7.0))
                        .child(toggle_row_button(
                            "toggle-click-through",
                            "鼠标穿透",
                            ICON_CLICK_THROUGH,
                            click_through,
                            |cx| {
                                let next =
                                    !cx.global::<AppState>().save.preferences.click_through;
                                state::set_click_through(next, cx);
                            },
                        ))
                        .child(toggle_row_button(
                            "toggle-patrol",
                            "自由漫步",
                            ICON_PATROL,
                            patrol_enabled,
                            |cx| {
                                let next =
                                    !cx.global::<AppState>().save.preferences.patrol_enabled;
                                state::set_patrol_enabled(next, cx);
                            },
                        )),
                ),
        )
        // 5. 底部轻操作行（无冗余 footer_hint）
        .child(
            div()
                .flex()
                .gap(px(7.0))
                .child(utility_button(
                    "desktop-reset",
                    "复位到任务栏",
                    ICON_RESET,
                    INK_PRIMARY,
                    BG_HOVER,
                    state::reset_positions,
                ))
                .child(utility_button(
                    "desktop-quit",
                    "退出",
                    ICON_QUIT,
                    QUIT_INK,
                    QUIT_HOVER,
                    state::quit_app,
                )),
        )
}

fn render_growth_tab(
    save: &tietie_memory::SaveState,
    reminders: ReminderRuntime,
    pocket_count: usize,
    music: &tietie_core::MusicBeatSnapshot,
    env: tietie_core::DesktopEnvSnapshot,
) -> impl IntoElement {
    let growth = &save.growth;
    let prefs = &save.preferences;
    let bond = growth.bond_level();
    let p = growth.personality;
    let total_w = (p.focused + p.foodie + p.chatty + p.clingy).max(1.0);
    let dominant = p.dominant();

    let water_remain = if prefs.water_reminder_mins == 0 {
        None
    } else {
        let remain = (prefs.water_reminder_mins * 60).saturating_sub(reminders.water_elapsed_secs);
        Some(format!("约 {} 分后", remain.div_ceil(60).max(1)))
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        // 1. 番茄钟卡（支持 15 / 25 / 45 分档位切换）
        .child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(15.0))
                .bg(rgba(BG_HERO_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(icon(ICON_FOCUS, ACCENT).size(px(15.0)))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(INK_SECONDARY))
                                                .child("番茄钟"),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(26.0))
                                        .line_height(px(30.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(INK_PRIMARY))
                                        .child(format_mm_ss(reminders.pomodoro_remaining_secs)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .w(px(96.0))
                                .child(
                                    div()
                                        .id("pomodoro-toggle")
                                        .h(px(30.0))
                                        .rounded(px(9.5))
                                        .bg(rgb(ACCENT))
                                        .text_color(rgb(BG_CARD))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .hover(|s| s.bg(rgb(ACCENT_HOVER)))
                                        .on_click(|_, _, cx| cx.defer(state::toggle_pomodoro))
                                        .child(reminders.pomodoro_action(prefs.pomodoro_mins)),
                                )
                                .child(
                                    div()
                                        .id("pomodoro-reset")
                                        .h(px(22.0))
                                        .rounded(px(8.0))
                                        .bg(rgb(BG_CARD))
                                        .border_1()
                                        .border_color(rgb(BORDER_SUBTLE))
                                        .text_color(rgb(INK_SECONDARY))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(11.0))
                                        .hover(|s| s.bg(rgb(BG_HOVER)))
                                        .on_click(|_, _, cx| cx.defer(state::reset_pomodoro))
                                        .child("重置"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(26.0))
                        .p(px(2.0))
                        .gap(px(2.5))
                        .rounded(px(8.5))
                        .bg(rgb(TRACK_BG))
                        .border_1()
                        .border_color(rgb(TRACK_BORDER))
                        .flex()
                        .children(
                            [("pomo-15", "15分", 15), ("pomo-25", "25分", 25), ("pomo-45", "45分", 45)]
                                .map(|(id, label, mins)| {
                                    track_segment(
                                        id,
                                        label,
                                        prefs.pomodoro_mins == mins,
                                        11.0,
                                        6.5,
                                        false,
                                        move |cx| state::set_pomodoro_mins(mins, cx),
                                    )
                                }),
                        ),
                ),
        )
        // 2. 喝水提醒
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(9.0))
                .rounded(px(14.0))
                .bg(rgba(BG_CARD_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child("喝水提醒"),
                        )
                        .when_some(water_remain, |row, remain| {
                            row.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(INK_SECONDARY))
                                    .child(remain),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(28.0))
                        .p(px(2.0))
                        .gap(px(2.5))
                        .rounded(px(9.0))
                        .bg(rgb(TRACK_BG))
                        .border_1()
                        .border_color(rgb(TRACK_BORDER))
                        .flex()
                        .children(
                            [
                                ("water-0", "关闭", 0),
                                ("water-30", "30分", 30),
                                ("water-45", "45分", 45),
                                ("water-60", "60分", 60),
                            ]
                            .map(|(id, label, mins)| {
                                track_segment(
                                    id,
                                    label,
                                    prefs.water_reminder_mins == mins,
                                    11.5,
                                    7.0,
                                    false,
                                    move |cx| state::set_water_reminder_mins(mins, cx),
                                )
                            }),
                        ),
                ),
        )
        // 3. 性格与互动记录
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(9.0))
                .rounded(px(14.0))
                .bg(rgba(BG_CARD_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("性格"),
                                )
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(1.0))
                                        .rounded_full()
                                        .bg(rgb(BG_SELECTED))
                                        .text_size(px(10.5))
                                        .text_color(rgb(ACCENT))
                                        .child(dominant.label()),
                                ),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(10.5))
                                .text_color(rgb(INK_SECONDARY))
                                .child(format!(
                                    "{}分 · 投喂{} · 摸头{}",
                                    growth.companion_minutes,
                                    growth.total_snacks,
                                    growth.total_pats
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(personality_bar("专注", p.focused / total_w, 0x7A8854))
                        .child(personality_bar("吃货", p.foodie / total_w, 0xB7743A)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(personality_bar("话痨", p.chatty / total_w, 0x8F7062))
                        .child(personality_bar("粘人", p.clingy / total_w, 0xA85745)),
                ),
        )
        // 4. 羁绊里程碑（极简圆点状态替代文字标签）
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(9.0))
                .rounded(px(14.0))
                .bg(rgba(BG_CARD_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(4.5))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child("羁绊里程碑"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ACCENT))
                                .child(bond.title()),
                        ),
                )
                .children(BondUnlock::ALL.into_iter().map(|item| {
                    let unlocked = bond >= item.required;
                    let lv_tag = match item.required {
                        BondLevel::Lv1 => "Lv.1",
                        BondLevel::Lv2 => "Lv.2",
                        BondLevel::Lv3 => "Lv.3",
                        BondLevel::Lv4 => "Lv.4",
                    };
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .py(px(1.5))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .w(px(30.0))
                                        .font_family("Consolas")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(if unlocked {
                                            ACCENT
                                        } else {
                                            INK_SECONDARY
                                        }))
                                        .child(lv_tag),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(if unlocked {
                                            INK_PRIMARY
                                        } else {
                                            INK_SECONDARY
                                        }))
                                        .child(item.title),
                                ),
                        )
                        .child(
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(rgb(if unlocked { UNLOCKED_DOT } else { TRACK_BORDER })),
                        )
                })),
        )
        // 5. 尺寸与静默偏好（零括号说明）
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(9.0))
                .rounded(px(14.0))
                .bg(rgba(BG_CARD_FROST))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child("宠物尺寸"),
                        )
                        .child(
                            div()
                                .w(px(228.0))
                                .h(px(27.0))
                                .p(px(2.0))
                                .gap(px(2.0))
                                .rounded(px(8.5))
                                .bg(rgb(TRACK_BG))
                                .border_1()
                                .border_color(rgb(TRACK_BORDER))
                                .flex()
                                .children(
                                    [
                                        ("scale-75", "75%", 0.75),
                                        ("scale-100", "100%", 1.0),
                                        ("scale-125", "125%", 1.25),
                                        ("scale-150", "150%", 1.5),
                                    ]
                                    .map(|(id, label, s)| {
                                        track_segment(
                                            id,
                                            label,
                                            (prefs.scale - s).abs() < 0.05,
                                            11.0,
                                            6.5,
                                            true,
                                            move |cx| state::set_pet_scale(s, cx),
                                        )
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child("流汗时长"),
                        )
                        .child(
                            div()
                                .w(px(228.0))
                                .h(px(27.0))
                                .p(px(2.0))
                                .gap(px(2.0))
                                .rounded(px(8.5))
                                .bg(rgb(TRACK_BG))
                                .border_1()
                                .border_color(rgb(TRACK_BORDER))
                                .flex()
                                .children(
                                    [
                                        ("sweat-15", "15秒", 15),
                                        ("sweat-30", "30秒", 30),
                                        ("sweat-60", "60秒", 60),
                                        ("sweat-0", "关闭", 0),
                                    ]
                                    .map(|(id, label, secs)| {
                                        track_segment(
                                            id,
                                            label,
                                            prefs.typing_sweat_secs == secs,
                                            11.0,
                                            6.5,
                                            false,
                                            move |cx| state::set_typing_sweat_secs(secs, cx),
                                        )
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("toggle-music-groove")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(|_, _, cx| {
                            cx.defer(|cx| {
                                let next =
                                    !cx.global::<AppState>().save.preferences.music_groove_enabled;
                                state::set_music_groove_enabled(next, cx);
                            });
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(INK_PRIMARY))
                                        .child("音乐踩点律动"),
                                )
                                .when_some(
                                    music.active.then(|| music.track_label()).flatten(),
                                    |row, title| {
                                        row.child(
                                            div()
                                                .max_w(px(150.0))
                                                .truncate()
                                                .text_size(px(10.5))
                                                .text_color(rgb(ACCENT))
                                                .child(format!("♪ {title}")),
                                        )
                                    },
                                ),
                        )
                        .child(switch_pill(prefs.music_groove_enabled)),
                )
                .child(
                    div()
                        .id("toggle-env-awareness")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(|_, _, cx| {
                            cx.defer(|cx| {
                                let next =
                                    !cx.global::<AppState>().save.preferences.env_awareness_enabled;
                                state::set_env_awareness_enabled(next, cx);
                            });
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(INK_PRIMARY))
                                        .child("桌面环境共鸣"),
                                )
                                .when(prefs.env_awareness_enabled, |row| {
                                    let status = if env.overheating {
                                        format!("CPU {:.0}% 热", env.cpu_percent)
                                    } else if let Some(pct) = env.battery_percent {
                                        format!("CPU {:.0}% · 电 {pct}%", env.cpu_percent)
                                    } else {
                                        format!("CPU {:.0}%", env.cpu_percent)
                                    };
                                    row.child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(rgb(INK_SECONDARY))
                                            .child(status),
                                    )
                                }),
                        )
                        .child(switch_pill(prefs.env_awareness_enabled)),
                )
                .child(
                    div()
                        .id("open-pocket-from-panel")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(|_, _, cx| cx.defer(pocket::toggle_pocket_window))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(INK_PRIMARY))
                                .child("随身中转兜（拖文件给小熊）"),
                        )
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(2.5))
                                .rounded_full()
                                .bg(rgb(BG_SELECTED))
                                .border_1()
                                .border_color(rgb(BORDER_SELECTED))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(ACCENT))
                                .child(if pocket_count > 0 {
                                    format!("打开 ({pocket_count})")
                                } else {
                                    "打开".to_string()
                                }),
                        ),
                )
                .child(
                    div()
                        .id("toggle-muted")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(|_, _, cx| {
                            cx.defer(|cx| {
                                let next = !cx.global::<AppState>().save.preferences.muted;
                                state::set_muted(next, cx);
                            });
                        })
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(INK_PRIMARY))
                                .child("暂停闲聊和自动互动"),
                        )
                        .child(switch_pill(prefs.muted)),
                ),
        )
}

fn control_row(label: &'static str, control: impl IntoElement) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .w(px(32.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(INK_SECONDARY))
                .child(label),
        )
        .child(control)
}

fn tab_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    pulse_dot: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h_full()
        .rounded(px(8.5))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .text_size(px(12.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(rgb(if active { BG_CARD } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if active { BORDER_SUBTLE } else { TRACK_BG }))
        .text_color(rgb(if active { INK_PRIMARY } else { INK_SECONDARY }))
        .hover(move |s| {
            s.bg(rgb(if active { BG_CARD } else { BG_HOVER }))
        })
        .on_click(on_click)
        .child(label)
        .when(pulse_dot, |el| {
            el.child(div().size(px(5.5)).rounded_full().bg(rgb(ACCENT)))
        })
}

fn snack_button(id: &'static str, snack: SnackKind, sprites: &SpriteCache) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(36.0))
        .px(px(8.0))
        .rounded(px(11.0))
        .bg(rgba(BG_CARD_FROST))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .text_color(rgb(INK_PRIMARY))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .hover(|s| s.bg(rgb(BG_HOVER)).border_color(rgb(BORDER_SELECTED)))
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| state::feed_snack_kind(snack, cx));
        })
        .child(img(sprites.snack(snack)).size(px(25.0)).object_fit(ObjectFit::Contain))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .child(snack.label()),
        )
}

fn secondary_action_button(
    id: &'static str,
    label: &'static str,
    icon_bytes: &'static [u8],
    action: fn(&mut gpui_kit::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(34.0))
        .px(px(10.0))
        .rounded(px(11.0))
        .bg(rgba(BG_CARD_FROST))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .text_color(rgb(INK_PRIMARY))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .hover(|s| s.bg(rgb(BG_HOVER)))
        .on_click(move |_, _, cx| cx.defer(action))
        .child(icon(icon_bytes, ACCENT).size(px(16.0)))
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
}

fn track_segment(
    id: &'static str,
    label: &'static str,
    active: bool,
    font_size: f32,
    radius: f32,
    mono: bool,
    on_click: impl Fn(&mut gpui_kit::App) + Copy + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h_full()
        .rounded(px(radius))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .when(mono, |el| el.font_family("Consolas"))
        .text_size(px(font_size))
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

fn personality_bar(label: &'static str, fraction: f32, color: u32) -> impl IntoElement {
    let pct = (fraction * 100.0).round().clamp(0.0, 100.0);
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(INK_PRIMARY))
                        .child(label),
                )
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(10.5))
                        .text_color(rgb(INK_SECONDARY))
                        .child(format!("{pct:.0}%")),
                ),
        )
        .child(meter(fraction, color, 4.5))
}

fn icon(bytes: &[u8], color: u32) -> Svg {
    svg().data(bytes).size(px(18.0)).text_color(rgb(color))
}

fn avatar_tile(portrait: std::sync::Arc<gpui_kit::RenderImage>, bg_hex: u32) -> impl IntoElement {
    div()
        .size(px(46.0))
        .p(px(2.5))
        .rounded(px(13.0))
        .bg(rgb(bg_hex))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(img(portrait).size_full().object_fit(ObjectFit::Contain))
}

fn meter(fraction: f32, fill: u32, height: f32) -> impl IntoElement {
    div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(rgb(TRACK_BG))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui_kit::relative(fraction.clamp(0.0, 1.0)))
                .rounded_full()
                .bg(rgb(fill)),
        )
}

fn vital_card(
    label: &'static str,
    value: f32,
    icon_bytes: &'static [u8],
    chip_bg: u32,
    icon_color: u32,
    fill_color: u32,
) -> impl IntoElement {
    let clamped = value.clamp(0.0, 100.0);
    div()
        .flex_1()
        .h(px(48.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(13.0))
        .bg(rgba(BG_CARD_FROST))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .size(px(20.0))
                                .rounded(px(6.0))
                                .bg(rgb(chip_bg))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(icon_bytes, icon_color).size(px(14.0))),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(INK_PRIMARY))
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK_PRIMARY))
                        .child(format!("{:.0}%", clamped)),
                ),
        )
        .child(meter(clamped / 100.0, fill_color, 4.0))
}

fn switch_pill(enabled: bool) -> impl IntoElement {
    div()
        .w(px(34.0))
        .h(px(18.0))
        .px(px(2.5))
        .rounded_full()
        .bg(rgb(if enabled { ACCENT } else { TRACK_BORDER }))
        .flex()
        .items_center()
        .when(enabled, |el| el.justify_end())
        .when(!enabled, |el| el.justify_start())
        .child(div().size(px(13.0)).rounded_full().bg(rgb(BG_CARD)))
}

fn toggle_row_button(
    id: &'static str,
    label: &'static str,
    icon_bytes: &'static [u8],
    enabled: bool,
    action: fn(&mut gpui_kit::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(34.0))
        .px(px(9.0))
        .rounded(px(10.0))
        .bg(rgb(if enabled { BG_SELECTED } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if enabled {
            BORDER_SELECTED
        } else {
            TRACK_BORDER
        }))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .hover(move |s| s.bg(rgb(if enabled { BG_SELECTED } else { BG_HOVER })))
        .on_click(move |_, _, cx| cx.defer(action))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.5))
                .child(
                    icon(
                        icon_bytes,
                        if enabled { ACCENT } else { INK_SECONDARY },
                    )
                    .size(px(15.0)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(INK_PRIMARY))
                        .child(label),
                ),
        )
        .child(switch_pill(enabled))
}

fn utility_button(
    id: &'static str,
    label: &'static str,
    icon_bytes: &'static [u8],
    ink_color: u32,
    hover_bg: u32,
    action: fn(&mut gpui_kit::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(34.0))
        .px(px(10.0))
        .rounded(px(11.0))
        .bg(rgba(BG_CARD_FROST))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .text_color(rgb(ink_color))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_click(move |_, _, cx| cx.defer(action))
        .child(icon(icon_bytes, ink_color).size(px(16.0)))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
}

fn bond_progress(bond: BondLevel, exp: u64) -> (f32, String) {
    let base = match bond {
        BondLevel::Lv1 => 0,
        BondLevel::Lv2 => 100,
        BondLevel::Lv3 => 300,
        BondLevel::Lv4 => 700,
    };
    match bond.next_threshold() {
        Some(next) => {
            let span = next.saturating_sub(base).max(1);
            let frac = (exp.saturating_sub(base) as f32 / span as f32).clamp(0.0, 1.0);
            (frac, format!("{exp}/{next}"))
        }
        None => (1.0, "MAX".to_string()),
    }
}

fn format_mm_ss(total_secs: u32) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}
