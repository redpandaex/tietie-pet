//! 伴生面板（Companion Window）— Phase 1 暖奶油自定义标题栏 + 双标签照料与成长中心。
//!
//! - 彻底替代原生灰蓝 Windows 标题栏：使用 `appears_transparent: true` + `WindowControlArea::Drag`
//!   打造一体化暖奶油顶栏（含真实双熊徽章 Icon、状态胶囊与自绘最小化/关闭按钮）。
//! - Tab 1「陪伴照料」：双熊 Hero 头卡 + 2×2 四维状态 + 3 种零食背包（含草莓蛋糕合体演出）
//!   + 摸头/双熊贴贴 + 显示模式 + 桌面控制。
//! - Tab 2「成长与轻提醒」：离线番茄钟 + 护眼喝水提醒 + 四维性格演化 + Lv.1~Lv.4 羁绊解锁清单
//!   + 宠物实时缩放（75%~150%）+ 静默待机气泡开关。

use gpui::{
    Context, FontWeight, ObjectFit, Svg, Window, WindowControlArea, div, img, prelude::*, px, rgb,
    svg,
};
use tietie_core::{BearKind, BondLevel, BondUnlock, DisplayMode, SnackKind, TypingMode};

use crate::state::{self, AppState, ReminderRuntime};

const ICON_HEART: &[u8] = include_bytes!("../../../assets/icons/heart.svg");
const ICON_FULLNESS: &[u8] = include_bytes!("../../../assets/icons/fullness.svg");
const ICON_ENERGY: &[u8] = include_bytes!("../../../assets/icons/energy.svg");
const ICON_MOOD: &[u8] = include_bytes!("../../../assets/icons/mood.svg");
const ICON_FOCUS: &[u8] = include_bytes!("../../../assets/icons/focus.svg");
const ICON_CLICK_THROUGH: &[u8] = include_bytes!("../../../assets/icons/click_through.svg");
const ICON_PATROL: &[u8] = include_bytes!("../../../assets/icons/patrol.svg");
const ICON_SNACK: &[u8] = include_bytes!("../../../assets/icons/snack.svg");
const ICON_RESET: &[u8] = include_bytes!("../../../assets/icons/reset.svg");
const ICON_QUIT: &[u8] = include_bytes!("../../../assets/icons/quit.svg");
const ICON_PAW: &[u8] = include_bytes!("../../../assets/icons/paw.svg");

const ICON_MINIMIZE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M3.5 8.5h9"/></svg>"#;
const ICON_CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M4.2 4.2 11.8 11.8M11.8 4.2 4.2 11.8"/></svg>"#;

// 暖奶油手作色板
const BG_WINDOW: u32 = 0xF5EBDF;
const BG_TITLEBAR: u32 = 0xEFE1D2;
const BG_CARD: u32 = 0xFFFAF3;
const BG_HERO: u32 = 0xFCEDE2;
const INK_PRIMARY: u32 = 0x3C2922;
const INK_SECONDARY: u32 = 0x70564A;
const BORDER_SUBTLE: u32 = 0xDDC6B4;
const BORDER_TITLEBAR: u32 = 0xE2CEBC;
const ACCENT_TERRACOTTA: u32 = 0x9B4937;
const ACCENT_TERRACOTTA_HOVER: u32 = 0x843B2E;
const BG_SELECTED: u32 = 0xF6DDD0;
const BORDER_SELECTED: u32 = 0xBD7A63;
const BG_HOVER: u32 = 0xF8EADF;
const TRACK_BG: u32 = 0xEFE1D3;
const TRACK_BORDER: u32 = 0xDEC8B5;
const QUIT_INK: u32 = 0x8B3D3A;
const QUIT_HOVER: u32 = 0xF5D9D4;
const UNLOCKED_BG: u32 = 0xEDF1DF;
const UNLOCKED_INK: u32 = 0x52643E;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompanionTab {
    Care,
    GrowthAndReminders,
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
        let (
            save,
            reminders,
            yier_portrait,
            bubu_portrait,
            app_icon,
            yier_disk,
            bubu_disk,
            duo_active,
        ) = {
            let app = cx.global::<AppState>();
            (
                app.save.clone(),
                app.reminders,
                app.sprites.portrait(BearKind::Yier),
                app.sprites.portrait(BearKind::Bubu),
                app.sprites.app_icon(),
                app.sprites.using_disk_sprites(BearKind::Yier),
                app.sprites.using_disk_sprites(BearKind::Bubu),
                app.duo_overlay.is_some(),
            )
        };

        let active_tab = self.tab;
        let click_through = save.preferences.click_through;
        let typing_mode = save.preferences.typing_mode;

        let body = match active_tab {
            CompanionTab::Care => render_care_tab(
                &save,
                yier_portrait,
                bubu_portrait,
                yier_disk,
                bubu_disk,
                duo_active,
            )
            .into_any_element(),
            CompanionTab::GrowthAndReminders => {
                render_growth_tab(&save, reminders).into_any_element()
            }
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG_WINDOW))
            .text_color(rgb(INK_PRIMARY))
            .font_family("Microsoft YaHei UI")
            // 顶部一体化自定义暖奶油标题栏（42px）
            .child(render_custom_titlebar(
                app_icon,
                reminders,
                click_through,
                typing_mode,
            ))
            // 内容主容器（padding 16/12/14，零冗余留白）
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .px(px(16.0))
                    .pt(px(10.0))
                    .pb(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    // 顶部双标签切换栏（34px）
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
                                "陪伴照料",
                                active_tab == CompanionTab::Care,
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.set_tab(CompanionTab::Care, cx);
                                }),
                            ))
                            .child(tab_pill(
                                "tab-growth",
                                "成长与轻提醒",
                                active_tab == CompanionTab::GrowthAndReminders,
                                reminders.pomodoro_running,
                                cx.listener(|this, _, _, cx| {
                                    this.set_tab(CompanionTab::GrowthAndReminders, cx);
                                }),
                            )),
                    )
                    .child(body),
            )
    }
}

fn render_custom_titlebar(
    app_icon: Option<std::sync::Arc<gpui::RenderImage>>,
    reminders: ReminderRuntime,
    click_through: bool,
    typing_mode: TypingMode,
) -> impl IntoElement {
    let (status_label, status_bg, status_border, status_ink) = if reminders.pomodoro_running {
        (
            format!("专注 {}", format_mm_ss(reminders.pomodoro_remaining_secs)),
            BG_SELECTED,
            BORDER_SELECTED,
            ACCENT_TERRACOTTA,
        )
    } else if click_through {
        (
            "穿透中".to_string(),
            QUIT_HOVER,
            BORDER_SELECTED,
            QUIT_INK,
        )
    } else if typing_mode.is_active() {
        (
            typing_mode.label().to_string(),
            BG_SELECTED,
            BORDER_SELECTED,
            ACCENT_TERRACOTTA,
        )
    } else {
        (
            "离线陪伴".to_string(),
            BG_CARD,
            BORDER_SUBTLE,
            INK_SECONDARY,
        )
    };

    div()
        .w_full()
        .h(px(42.0))
        .px(px(12.0))
        .bg(rgb(BG_TITLEBAR))
        .border_b_1()
        .border_color(rgb(BORDER_TITLEBAR))
        .flex()
        .items_center()
        .justify_between()
        // 左侧与中间可拖拽标题区（原生 Win32 HTCAPTION 手感）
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
                        .size(px(24.0))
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
                        .child("一二布布 · 贴贴"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(rgb(status_bg))
                        .border_1()
                        .border_color(rgb(status_border))
                        .font_family(if reminders.pomodoro_running {
                            "Consolas"
                        } else {
                            "Microsoft YaHei UI"
                        })
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(status_ink))
                        .child(status_label),
                ),
        )
        // 右侧自绘暖色窗口控制按钮（最小化 / 关闭）
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .id("titlebar-minimize")
                        .w(px(30.0))
                        .h(px(28.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(rgb(0xE4D1BE)))
                        .on_click(|_, window, _| window.minimize_window())
                        .child(svg().data(ICON_MINIMIZE).size(px(15.0)).text_color(rgb(INK_PRIMARY))),
                )
                .child(
                    div()
                        .id("titlebar-close")
                        .w(px(30.0))
                        .h(px(28.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(rgb(QUIT_HOVER)))
                        .on_click(|_, window, _| window.remove_window())
                        .child(svg().data(ICON_CLOSE).size(px(15.0)).text_color(rgb(QUIT_INK))),
                ),
        )
}

fn render_care_tab(
    save: &tietie_memory::SaveState,
    yier_portrait: std::sync::Arc<gpui::RenderImage>,
    bubu_portrait: std::sync::Arc<gpui::RenderImage>,
    yier_disk: bool,
    bubu_disk: bool,
    duo_active: bool,
) -> impl IntoElement {
    let growth = &save.growth;
    let prefs = &save.preferences;
    let bond = growth.bond_level();
    let dominant = growth.personality.dominant();
    let click_through = prefs.click_through;
    let patrol_enabled = prefs.patrol_enabled;
    let display_mode = prefs.display_mode;
    let typing_mode = prefs.typing_mode;
    let is_dual = display_mode == DisplayMode::Dual;

    let mood_subtitle = if duo_active {
        "正在桌面贴贴中♡"
    } else if growth.stats.mood < 40.0 {
        "想要抱抱"
    } else if growth.stats.mood < 75.0 {
        "安静陪伴中"
    } else {
        "今天心情很好"
    };

    let (bond_fraction, bond_readout) = bond_progress(bond, growth.bond_exp);

    let footer_hint = if click_through {
        "防打扰鼠标穿透已开启 · 可从系统托盘随时关闭穿透".to_string()
    } else {
        let source = if yier_disk && bubu_disk {
            "本地手绘精灵已加载"
        } else {
            "内置占位精灵"
        };
        let agent_note = {
            #[cfg(feature = "agent")]
            {
                use tietie_agent::AgentBackend;
                if tietie_agent::OfflineFallbackAgent.is_online() {
                    "Agent 在线"
                } else {
                    "Agent 离线降级"
                }
            }
            #[cfg(not(feature = "agent"))]
            {
                "纯离线陪伴"
            }
        };
        format!(
            "{source} · {agent_note} · 累计陪伴 {} 分钟",
            growth.companion_minutes
        )
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(9.0))
        // 1. Hero 双熊照料头卡（136px）
        .child(
            div()
                .w_full()
                .h(px(136.0))
                .px(px(15.0))
                .py(px(12.0))
                .rounded(px(18.0))
                .bg(rgb(BG_HERO))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .shadow_sm()
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .text_size(px(21.0))
                                        .line_height(px(26.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(INK_PRIMARY))
                                        .child("一二和布布"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(7.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .line_height(px(16.0))
                                                .text_color(rgb(INK_SECONDARY))
                                                .child(mood_subtitle),
                                        )
                                        .child(
                                            div()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded_full()
                                                .bg(rgb(BG_SELECTED))
                                                .border_1()
                                                .border_color(rgb(BORDER_SELECTED))
                                                .text_size(px(11.0))
                                                .line_height(px(14.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(ACCENT_TERRACOTTA))
                                                .child(dominant.label()),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(6.0))
                                .child(avatar_tile(yier_portrait, 0xF9DED3, 0.0))
                                .child(avatar_tile(bubu_portrait, 0xEEDACA, 6.0)),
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
                                        .gap(px(6.0))
                                        .child(icon(ICON_HEART, ACCENT_TERRACOTTA).size(px(15.0)))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .line_height(px(16.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(INK_PRIMARY))
                                                .child(bond.title()),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(11.5))
                                        .line_height(px(15.0))
                                        .text_color(rgb(INK_SECONDARY))
                                        .child(bond_readout),
                                ),
                        )
                        .child(meter(bond_fraction, ACCENT_TERRACOTTA)),
                ),
        )
        // 2. 2×2 Bento 四维状态卡（120px）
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
        // 3. 投喂背包 & 双熊互动区
        .child(
            div()
                .w_full()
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
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(INK_SECONDARY))
                                .child("投喂背包与互动"),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .line_height(px(15.0))
                                .text_color(rgb(INK_SECONDARY))
                                .child(format!(
                                    "投喂 ×{} · 摸头 ×{}",
                                    growth.total_snacks, growth.total_pats
                                )),
                        ),
                )
                // 3 种零食快捷行（38px）
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(snack_button(
                            "snack-milk-tea",
                            SnackKind::MilkTea,
                            true,
                            None,
                        ))
                        .child(snack_button(
                            "snack-cake",
                            SnackKind::StrawberryCake,
                            false,
                            if is_dual { Some("合体") } else { None },
                        ))
                        .child(snack_button(
                            "snack-watermelon",
                            SnackKind::Watermelon,
                            false,
                            None,
                        )),
                )
                // 摸头 + 双熊贴贴抱抱演出行（36px）
                .child(
                    div()
                        .flex()
                        .gap(px(7.0))
                        .child(secondary_action_button(
                            "care-pat",
                            "摸头互动",
                            ICON_PAW,
                            None,
                            state::pat_visible_bears,
                        ))
                        .child(secondary_action_button(
                            "care-duo-hug",
                            "双熊贴贴抱抱",
                            ICON_HEART,
                            if is_dual { Some("合体") } else { None },
                            state::trigger_duo_hug,
                        )),
                ),
        )
        // 4. 键盘同步打字模式（真实按键映射 + 变速流汗）
        .child(
            div()
                .w_full()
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
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(INK_SECONDARY))
                                .child("键盘同步打字（仅本地键位映射）"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(if typing_mode.is_active() {
                                    ACCENT_TERRACOTTA
                                } else {
                                    INK_SECONDARY
                                }))
                                .child(if typing_mode.is_active() {
                                    "实时同步中"
                                } else {
                                    "未开启"
                                }),
                        ),
                )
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
                        .child(typing_mode_segment(
                            "typing-off",
                            "关闭键盘",
                            typing_mode == TypingMode::Off,
                            TypingMode::Off,
                        ))
                        .child(typing_mode_segment(
                            "typing-solo",
                            "单熊键盘",
                            typing_mode == TypingMode::Solo,
                            TypingMode::Solo,
                        ))
                        .child(typing_mode_segment(
                            "typing-duo",
                            "双熊共用",
                            typing_mode == TypingMode::DuoShared,
                            TypingMode::DuoShared,
                        )),
                ),
        )
        // 5. 显示模式分段控件
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(INK_SECONDARY))
                        .child("显示模式"),
                )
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
                        .child(mode_segment(
                            "mode-dual",
                            "双熊同屏",
                            display_mode == DisplayMode::Dual,
                            DisplayMode::Dual,
                        ))
                        .child(mode_segment(
                            "mode-yier",
                            "只要一二",
                            display_mode == DisplayMode::YierOnly,
                            DisplayMode::YierOnly,
                        ))
                        .child(mode_segment(
                            "mode-bubu",
                            "只要布布",
                            display_mode == DisplayMode::BubuOnly,
                            DisplayMode::BubuOnly,
                        )),
                ),
        )
        // 5. 桌面控制两行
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
                        .child(toggle_row_button(
                            "toggle-click-through",
                            "防打扰穿透",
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
                )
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
                            "退出桌宠",
                            ICON_QUIT,
                            QUIT_INK,
                            QUIT_HOVER,
                            state::quit_app,
                        )),
                ),
        )
        // 6. 底部极简状态条
        .child(
            div()
                .pt(px(2.0))
                .text_size(px(11.0))
                .line_height(px(15.0))
                .text_color(rgb(if click_through {
                    ACCENT_TERRACOTTA
                } else {
                    INK_SECONDARY
                }))
                .child(footer_hint),
        )
}

fn render_growth_tab(
    save: &tietie_memory::SaveState,
    reminders: ReminderRuntime,
) -> impl IntoElement {
    let growth = &save.growth;
    let prefs = &save.preferences;
    let bond = growth.bond_level();
    let p = growth.personality;
    let total_w = (p.focused + p.foodie + p.chatty + p.clingy).max(1.0);
    let dominant = p.dominant();

    let water_status = if prefs.water_reminder_mins == 0 {
        "已关闭".to_string()
    } else {
        let remain = (prefs.water_reminder_mins * 60).saturating_sub(reminders.water_elapsed_secs);
        format!(
            "每 {} 分钟 · 下次约 {} 分后",
            prefs.water_reminder_mins,
            remain.div_ceil(60).max(1)
        )
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        // 1. 离线番茄钟专注卡
        .child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(12.0))
                .rounded(px(16.0))
                .bg(rgb(BG_HERO))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(icon(ICON_FOCUS, ACCENT_TERRACOTTA).size(px(16.0)))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .line_height(px(18.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("离线番茄钟"),
                                )
                                .when(reminders.pomodoro_running, |el| {
                                    el.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded_full()
                                            .bg(rgb(ACCENT_TERRACOTTA))
                                            .text_size(px(10.0))
                                            .text_color(rgb(BG_CARD))
                                            .child("专注中"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(26.0))
                                .line_height(px(30.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(INK_PRIMARY))
                                .child(format_mm_ss(reminders.pomodoro_remaining_secs)),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .line_height(px(15.0))
                                .text_color(rgb(INK_SECONDARY))
                                .child("完成后自动加羁绊并冒泡提醒休息"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .w(px(106.0))
                        .child(
                            div()
                                .id("pomodoro-toggle")
                                .h(px(34.0))
                                .rounded(px(10.0))
                                .bg(rgb(ACCENT_TERRACOTTA))
                                .text_color(rgb(BG_CARD))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .hover(|s| s.bg(rgb(ACCENT_TERRACOTTA_HOVER)))
                                .on_click(|_, _, cx| cx.defer(state::toggle_pomodoro))
                                .child(if reminders.pomodoro_running {
                                    "暂停专注"
                                } else {
                                    "开始专注"
                                }),
                        )
                        .child(
                            div()
                                .id("pomodoro-reset")
                                .h(px(28.0))
                                .rounded(px(9.0))
                                .bg(rgb(BG_CARD))
                                .border_1()
                                .border_color(rgb(BORDER_SUBTLE))
                                .text_color(rgb(INK_SECONDARY))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.5))
                                .hover(|s| s.bg(rgb(BG_HOVER)))
                                .on_click(|_, _, cx| cx.defer(state::reset_pomodoro))
                                .child("重置 25:00"),
                        ),
                ),
        )
        // 2. 定时护眼喝水提醒
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(10.0))
                .rounded(px(14.0))
                .bg(rgb(BG_CARD))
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
                                .child("定时喝水护眼提醒"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(INK_SECONDARY))
                                .child(water_status),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(30.0))
                        .p(px(2.0))
                        .gap(px(3.0))
                        .rounded(px(9.0))
                        .bg(rgb(TRACK_BG))
                        .border_1()
                        .border_color(rgb(TRACK_BORDER))
                        .flex()
                        .child(water_pill("water-0", "关闭", 0, prefs.water_reminder_mins == 0))
                        .child(water_pill(
                            "water-30",
                            "30分",
                            30,
                            prefs.water_reminder_mins == 30,
                        ))
                        .child(water_pill(
                            "water-45",
                            "45分",
                            45,
                            prefs.water_reminder_mins == 45,
                        ))
                        .child(water_pill(
                            "water-60",
                            "60分",
                            60,
                            prefs.water_reminder_mins == 60,
                        )),
                ),
        )
        // 3. 四维性格演化画像
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(10.0))
                .rounded(px(14.0))
                .bg(rgb(BG_CARD))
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
                                        .child("性格演化倾向"),
                                )
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(1.0))
                                        .rounded_full()
                                        .bg(rgb(BG_SELECTED))
                                        .border_1()
                                        .border_color(rgb(BORDER_SELECTED))
                                        .text_size(px(10.5))
                                        .text_color(rgb(ACCENT_TERRACOTTA))
                                        .child(format!("主导：{}", dominant.label())),
                                ),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .text_color(rgb(INK_SECONDARY))
                                .child(format!("陪伴 {} 分钟", growth.companion_minutes)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(personality_bar("专注型", p.focused / total_w, 0x7A8854))
                        .child(personality_bar("吃货型", p.foodie / total_w, 0xB7743A)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(personality_bar("话痨型", p.chatty / total_w, 0x8F7062))
                        .child(personality_bar("粘人型", p.clingy / total_w, 0xA85745)),
                ),
        )
        // 4. Lv.1~Lv.4 羁绊解锁清单
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(10.0))
                .rounded(px(14.0))
                .bg(rgb(BG_CARD))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child("羁绊成长里程碑"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ACCENT_TERRACOTTA))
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
                        .py(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .w(px(32.0))
                                        .font_family("Consolas")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(if unlocked {
                                            ACCENT_TERRACOTTA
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
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(rgb(if unlocked { UNLOCKED_BG } else { TRACK_BG }))
                                .text_size(px(10.0))
                                .text_color(rgb(if unlocked {
                                    UNLOCKED_INK
                                } else {
                                    INK_SECONDARY
                                }))
                                .child(if unlocked { "已解锁" } else { "待解锁" }),
                        )
                })),
        )
        // 5. 桌宠缩放比例 & 静默待机设置
        .child(
            div()
                .w_full()
                .px(px(13.0))
                .py(px(10.0))
                .rounded(px(14.0))
                .bg(rgb(BG_CARD))
                .border_1()
                .border_color(rgb(BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(px(8.0))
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
                                .child("宠物尺寸缩放"),
                        )
                        .child(
                            div()
                                .w(px(240.0))
                                .h(px(28.0))
                                .p(px(2.0))
                                .gap(px(2.0))
                                .rounded(px(9.0))
                                .bg(rgb(TRACK_BG))
                                .border_1()
                                .border_color(rgb(TRACK_BORDER))
                                .flex()
                                .child(scale_pill("scale-75", "75%", 0.75, prefs.scale))
                                .child(scale_pill("scale-100", "100%", 1.0, prefs.scale))
                                .child(scale_pill("scale-125", "125%", 1.25, prefs.scale))
                                .child(scale_pill("scale-150", "150%", 1.5, prefs.scale)),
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
                                .text_size(px(12.0))
                                .text_color(rgb(INK_SECONDARY))
                                .child("安静免打扰（关闭待机随机闲聊气泡）"),
                        )
                        .child(switch_pill(prefs.muted)),
                ),
        )
}

fn tab_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    pulse_dot: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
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
            if active {
                s.bg(rgb(BG_CARD))
            } else {
                s.bg(rgb(BG_HOVER))
            }
        })
        .on_click(on_click)
        .child(label)
        .when(pulse_dot, |el| {
            el.child(div().size(px(6.0)).rounded_full().bg(rgb(ACCENT_TERRACOTTA)))
        })
}

fn snack_button(
    id: &'static str,
    snack: SnackKind,
    primary: bool,
    badge: Option<&'static str>,
) -> impl IntoElement {
    let (bg, border, ink, hover_bg) = if primary {
        (
            ACCENT_TERRACOTTA,
            ACCENT_TERRACOTTA,
            BG_CARD,
            ACCENT_TERRACOTTA_HOVER,
        )
    } else if badge.is_some() {
        (BG_HERO, BORDER_SELECTED, ACCENT_TERRACOTTA, BG_SELECTED)
    } else {
        (BG_CARD, BORDER_SUBTLE, INK_PRIMARY, BG_HOVER)
    };

    div()
        .id(id)
        .flex_1()
        .h(px(38.0))
        .px(px(8.0))
        .rounded(px(11.0))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_color(rgb(ink))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| state::feed_snack_kind(snack, cx));
        })
        .child(icon(ICON_SNACK, ink).size(px(16.0)))
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .child(snack.label()),
        )
        .when_some(badge, |el, tag| {
            el.child(
                div()
                    .px(px(4.5))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(rgb(ACCENT_TERRACOTTA))
                    .text_size(px(9.5))
                    .line_height(px(12.0))
                    .text_color(rgb(BG_CARD))
                    .child(tag),
            )
        })
}

fn secondary_action_button(
    id: &'static str,
    label: &'static str,
    icon_bytes: &'static [u8],
    badge: Option<&'static str>,
    action: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(36.0))
        .px(px(11.0))
        .rounded(px(11.0))
        .bg(rgb(BG_CARD))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .text_color(rgb(INK_PRIMARY))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .hover(|s| s.bg(rgb(BG_HOVER)))
        .on_click(move |_, _, cx| cx.defer(action))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(icon(icon_bytes, ACCENT_TERRACOTTA).size(px(18.0)))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                ),
        )
        .when_some(badge, |el, tag| {
            el.child(
                div()
                    .px(px(6.0))
                    .py(px(1.5))
                    .rounded_full()
                    .bg(rgb(BG_SELECTED))
                    .text_size(px(10.0))
                    .text_color(rgb(ACCENT_TERRACOTTA))
                    .child(tag),
            )
        })
}

fn water_pill(id: &'static str, label: &'static str, mins: u32, active: bool) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h_full()
        .rounded(px(7.0))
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
        .bg(rgb(if active { BG_SELECTED } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if active { BORDER_SELECTED } else { TRACK_BG }))
        .text_color(rgb(if active {
            ACCENT_TERRACOTTA
        } else {
            INK_SECONDARY
        }))
        .hover(move |s| {
            s.bg(rgb(if active { BG_SELECTED } else { BG_HOVER }))
        })
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| state::set_water_reminder_mins(mins, cx));
        })
        .child(label)
}

fn scale_pill(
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
        .rounded(px(7.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .font_family("Consolas")
        .text_size(px(11.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(rgb(if active { BG_SELECTED } else { TRACK_BG }))
        .border_1()
        .border_color(rgb(if active { BORDER_SELECTED } else { TRACK_BG }))
        .text_color(rgb(if active {
            ACCENT_TERRACOTTA
        } else {
            INK_SECONDARY
        }))
        .hover(move |s| {
            s.bg(rgb(if active { BG_SELECTED } else { BG_HOVER }))
        })
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| state::set_pet_scale(target_scale, cx));
        })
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
                        .text_size(px(11.0))
                        .text_color(rgb(INK_SECONDARY))
                        .child(format!("{pct:.0}%")),
                ),
        )
        .child(meter(fraction, color))
}

fn icon(bytes: &[u8], color: u32) -> Svg {
    svg().data(bytes).size(px(19.0)).text_color(rgb(color))
}

fn avatar_tile(
    portrait: std::sync::Arc<gpui::RenderImage>,
    bg_hex: u32,
    top_offset: f32,
) -> impl IntoElement {
    div()
        .mt(px(top_offset))
        .size(px(58.0))
        .p(px(3.0))
        .rounded(px(15.0))
        .bg(rgb(bg_hex))
        .border_1()
        .border_color(rgb(BORDER_SUBTLE))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(img(portrait).size_full().object_fit(ObjectFit::Contain))
}

fn meter(fraction: f32, fill: u32) -> impl IntoElement {
    div()
        .w_full()
        .h(px(7.0))
        .rounded_full()
        .border_1()
        .border_color(rgb(TRACK_BORDER))
        .bg(rgb(TRACK_BG))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(fraction.clamp(0.0, 1.0)))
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
        .h(px(56.0))
        .px(px(11.0))
        .py(px(8.0))
        .rounded(px(13.0))
        .bg(rgb(BG_CARD))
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
                        .gap(px(7.0))
                        .child(
                            div()
                                .size(px(24.0))
                                .rounded(px(7.0))
                                .bg(rgb(chip_bg))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(icon_bytes, icon_color).size(px(17.0))),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(INK_PRIMARY))
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .w(px(46.0))
                        .flex()
                        .justify_end()
                        .font_family("Consolas")
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK_PRIMARY))
                        .child(format!("{:.0}%", clamped)),
                ),
        )
        .child(meter(clamped / 100.0, fill_color))
}

fn mode_segment(
    id: &'static str,
    label: &'static str,
    active: bool,
    mode: DisplayMode,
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
        .text_size(px(12.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .border_1()
        .border_color(if active {
            rgb(BORDER_SELECTED)
        } else {
            rgb(TRACK_BG)
        })
        .bg(if active {
            rgb(BG_SELECTED)
        } else {
            rgb(TRACK_BG)
        })
        .text_color(if active {
            rgb(ACCENT_TERRACOTTA)
        } else {
            rgb(INK_SECONDARY)
        })
        .hover(move |s| {
            if active {
                s.bg(rgb(BG_SELECTED))
            } else {
                s.bg(rgb(BG_HOVER))
            }
        })
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| state::set_display_mode(mode, cx));
        })
        .child(label)
}

fn typing_mode_segment(
    id: &'static str,
    label: &'static str,
    active: bool,
    mode: TypingMode,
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
        .text_size(px(12.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .border_1()
        .border_color(if active {
            rgb(BORDER_SELECTED)
        } else {
            rgb(TRACK_BG)
        })
        .bg(if active {
            rgb(BG_SELECTED)
        } else {
            rgb(TRACK_BG)
        })
        .text_color(if active {
            rgb(ACCENT_TERRACOTTA)
        } else {
            rgb(INK_SECONDARY)
        })
        .hover(move |s| {
            if active {
                s.bg(rgb(BG_SELECTED))
            } else {
                s.bg(rgb(BG_HOVER))
            }
        })
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| state::set_typing_mode(mode, cx));
        })
        .child(label)
}

fn switch_pill(enabled: bool) -> impl IntoElement {
    if enabled {
        div()
            .w(px(46.0))
            .h(px(21.0))
            .px(px(4.0))
            .rounded_full()
            .bg(rgb(ACCENT_TERRACOTTA))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .pl(px(3.0))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(BG_CARD))
                    .child("开"),
            )
            .child(div().size(px(12.0)).rounded_full().bg(rgb(BG_CARD)))
    } else {
        div()
            .w(px(46.0))
            .h(px(21.0))
            .px(px(4.0))
            .rounded_full()
            .bg(rgb(TRACK_BG))
            .border_1()
            .border_color(rgb(TRACK_BORDER))
            .flex()
            .items_center()
            .justify_between()
            .child(div().size(px(12.0)).rounded_full().bg(rgb(BG_CARD)))
            .child(
                div()
                    .pr(px(3.0))
                    .text_size(px(10.5))
                    .text_color(rgb(INK_SECONDARY))
                    .child("关"),
            )
    }
}

fn toggle_row_button(
    id: &'static str,
    label: &'static str,
    icon_bytes: &'static [u8],
    enabled: bool,
    action: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(36.0))
        .px(px(10.0))
        .rounded(px(11.0))
        .bg(rgb(if enabled { BG_SELECTED } else { BG_CARD }))
        .border_1()
        .border_color(rgb(if enabled {
            BORDER_SELECTED
        } else {
            BORDER_SUBTLE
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
                .gap(px(6.0))
                .child(icon(
                    icon_bytes,
                    if enabled {
                        ACCENT_TERRACOTTA
                    } else {
                        INK_SECONDARY
                    },
                ))
                .child(
                    div()
                        .text_size(px(12.5))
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
    action: fn(&mut gpui::App),
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h(px(36.0))
        .px(px(10.0))
        .rounded(px(11.0))
        .bg(rgb(BG_CARD))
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
        .child(icon(icon_bytes, ink_color).size(px(18.0)))
        .child(
            div()
                .text_size(px(12.5))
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
        None => (1.0, "已满级".to_string()),
    }
}

fn format_mm_ss(total_secs: u32) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}
