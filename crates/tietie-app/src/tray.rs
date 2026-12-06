//! Windows 11 原生系统托盘集成（基于 `gpui-tray` + GPUI Actions）。

use gpui::{App, Menu, MenuItem, NoAction, actions};
use gpui_tray::{Icon, Tray};
use tietie_assets::load_tray_icon_rgba;
use tietie_core::{DisplayMode, SnackKind, TypingMode};

use crate::state::{self, AppState};

actions!(
    tietie_tray,
    [
        OpenCompanion,
        ToggleClickThrough,
        TogglePatrol,
        ModeDual,
        ModeYierOnly,
        ModeBubuOnly,
        TypingOff,
        TypingSolo,
        TypingDuo,
        FeedMilkTea,
        FeedStrawberryCake,
        FeedWatermelon,
        TriggerDuoHug,
        TogglePomodoro,
        Scale75,
        Scale100,
        Scale125,
        Scale150,
        ResetPositions,
        QuitApp,
    ]
);

pub fn install_tray(cx: &mut App) -> gpui_tray::Result<Tray> {
    cx.on_action(|_: &OpenCompanion, cx| state::open_or_focus_companion(cx))
        .on_action(|_: &ToggleClickThrough, cx| {
            let next = !cx.global::<AppState>().save.preferences.click_through;
            state::set_click_through(next, cx);
        })
        .on_action(|_: &TogglePatrol, cx| {
            let next = !cx.global::<AppState>().save.preferences.patrol_enabled;
            state::set_patrol_enabled(next, cx);
        })
        .on_action(|_: &ModeDual, cx| state::set_display_mode(DisplayMode::Dual, cx))
        .on_action(|_: &ModeYierOnly, cx| state::set_display_mode(DisplayMode::YierOnly, cx))
        .on_action(|_: &ModeBubuOnly, cx| state::set_display_mode(DisplayMode::BubuOnly, cx))
        .on_action(|_: &TypingOff, cx| state::set_typing_mode(TypingMode::Off, cx))
        .on_action(|_: &TypingSolo, cx| state::set_typing_mode(TypingMode::Solo, cx))
        .on_action(|_: &TypingDuo, cx| state::set_typing_mode(TypingMode::DuoShared, cx))
        .on_action(|_: &FeedMilkTea, cx| state::feed_snack_kind(SnackKind::MilkTea, cx))
        .on_action(|_: &FeedStrawberryCake, cx| {
            state::feed_snack_kind(SnackKind::StrawberryCake, cx)
        })
        .on_action(|_: &FeedWatermelon, cx| state::feed_snack_kind(SnackKind::Watermelon, cx))
        .on_action(|_: &TriggerDuoHug, cx| state::trigger_duo_hug(cx))
        .on_action(|_: &TogglePomodoro, cx| state::toggle_pomodoro(cx))
        .on_action(|_: &Scale75, cx| state::set_pet_scale(0.75, cx))
        .on_action(|_: &Scale100, cx| state::set_pet_scale(1.0, cx))
        .on_action(|_: &Scale125, cx| state::set_pet_scale(1.25, cx))
        .on_action(|_: &Scale150, cx| state::set_pet_scale(1.5, cx))
        .on_action(|_: &ResetPositions, cx| state::reset_positions(cx))
        .on_action(|_: &QuitApp, cx| state::quit_app(cx));

    let assets_root = cx.global::<AppState>().assets_root.clone();
    let icon_rgba = load_tray_icon_rgba(&assets_root, 32);
    let icon = Icon::from_rgba(icon_rgba, 32, 32).build()?;

    Tray::builder()
        .icon(icon)
        .title("贴贴桌宠")
        .tooltip("贴贴桌宠 · 一二 & 布布（左键打开伴生面板，右键菜单）")
        .on_activate(OpenCompanion)
        .menu(build_menu)
        .build(cx)
}

fn build_menu(cx: &mut App) -> Vec<MenuItem> {
    let app = cx.global::<AppState>();
    let prefs = &app.save.preferences;
    let bond = app.save.growth.bond_level();
    let mode = prefs.display_mode;
    let typing_mode = prefs.typing_mode;
    let click_through = prefs.click_through;
    let patrol = prefs.patrol_enabled;
    let scale = prefs.scale;
    let pomodoro_running = app.reminders.pomodoro_running;

    vec![
        MenuItem::action(
            format!("贴贴桌宠 · 一二 & 布布（{}）", bond.title()),
            NoAction,
        )
        .disabled(true),
        MenuItem::separator(),
        MenuItem::action("打开伴生面板", OpenCompanion),
        MenuItem::action("双熊贴贴抱抱演出", TriggerDuoHug)
            .disabled(mode != DisplayMode::Dual),
        MenuItem::submenu(Menu::new("投喂小零食").items([
            MenuItem::action("珍珠奶茶", FeedMilkTea),
            MenuItem::action("草莓蛋糕（双熊合体）", FeedStrawberryCake),
            MenuItem::action("冰镇西瓜", FeedWatermelon),
        ])),
        MenuItem::action(
            if pomodoro_running {
                "暂停离线番茄钟"
            } else {
                "开始 25 分钟离线番茄钟"
            },
            TogglePomodoro,
        ),
        MenuItem::separator(),
        MenuItem::action("防打扰鼠标穿透模式", ToggleClickThrough).checked(click_through),
        MenuItem::action("沿屏幕底部自由漫步", TogglePatrol).checked(patrol),
        MenuItem::submenu(Menu::new("键盘同步打字").items([
            MenuItem::action("关闭键盘同步", TypingOff).checked(typing_mode == TypingMode::Off),
            MenuItem::action("单熊独立键盘", TypingSolo).checked(typing_mode == TypingMode::Solo),
            MenuItem::action("双熊共用键盘", TypingDuo)
                .checked(typing_mode == TypingMode::DuoShared),
        ])),
        MenuItem::submenu(Menu::new("同屏角色模式").items([
            MenuItem::action(DisplayMode::Dual.label(), ModeDual)
                .checked(mode == DisplayMode::Dual),
            MenuItem::action(DisplayMode::YierOnly.label(), ModeYierOnly)
                .checked(mode == DisplayMode::YierOnly),
            MenuItem::action(DisplayMode::BubuOnly.label(), ModeBubuOnly)
                .checked(mode == DisplayMode::BubuOnly),
        ])),
        MenuItem::submenu(Menu::new("宠物缩放比例").items([
            MenuItem::action("75%（小巧）", Scale75).checked((scale - 0.75).abs() < 0.05),
            MenuItem::action("100%（默认）", Scale100).checked((scale - 1.0).abs() < 0.05),
            MenuItem::action("125%（偏大）", Scale125).checked((scale - 1.25).abs() < 0.05),
            MenuItem::action("150%（大号）", Scale150).checked((scale - 1.5).abs() < 0.05),
        ])),
        MenuItem::action("回到屏幕底部任务栏上方", ResetPositions),
        MenuItem::separator(),
        MenuItem::action("退出贴贴桌宠", QuitApp),
    ]
}
