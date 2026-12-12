//! Windows 11 原生系统托盘集成（极简直达菜单，免打开主面板即可完成全部操作）。

use gpui::{App, Menu, MenuItem, actions};
use gpui_tray::{Icon, Tray};
use tietie_assets::load_tray_icon_rgba;
use tietie_core::{DisplayMode, KeyboardFacing, SnackKind, TypingMode};

use crate::state::{self, AppState};
use crate::play;

actions!(
    tietie_tray,
    [
        OpenCompanion,
        ToggleClickThrough,
        TogglePatrol,
        ToggleMuted,
        ModeDual,
        ModeYierOnly,
        ModeBubuOnly,
        TypingOff,
        TypingSolo,
        TypingDuo,
        FaceBear,
        FaceViewer,
        Sweat15s,
        Sweat30s,
        Sweat60s,
        SweatOff,
        PatBears,
        TakeBreak,
        HideAndSeek,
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
        .on_action(|_: &ToggleMuted, cx| {
            let next = !cx.global::<AppState>().save.preferences.muted;
            state::set_muted(next, cx);
        })
        .on_action(|_: &ModeDual, cx| state::set_display_mode(DisplayMode::Dual, cx))
        .on_action(|_: &ModeYierOnly, cx| state::set_display_mode(DisplayMode::YierOnly, cx))
        .on_action(|_: &ModeBubuOnly, cx| state::set_display_mode(DisplayMode::BubuOnly, cx))
        .on_action(|_: &TypingOff, cx| state::set_typing_mode(TypingMode::Off, cx))
        .on_action(|_: &TypingSolo, cx| state::set_typing_mode(TypingMode::Solo, cx))
        .on_action(|_: &TypingDuo, cx| state::set_typing_mode(TypingMode::DuoShared, cx))
        .on_action(|_: &FaceBear, cx| state::set_keyboard_facing(KeyboardFacing::Bear, cx))
        .on_action(|_: &FaceViewer, cx| state::set_keyboard_facing(KeyboardFacing::Viewer, cx))
        .on_action(|_: &Sweat15s, cx| state::set_typing_sweat_secs(15, cx))
        .on_action(|_: &Sweat30s, cx| state::set_typing_sweat_secs(30, cx))
        .on_action(|_: &Sweat60s, cx| state::set_typing_sweat_secs(60, cx))
        .on_action(|_: &SweatOff, cx| state::set_typing_sweat_secs(0, cx))
        .on_action(|_: &PatBears, cx| state::pat_visible_bears(cx))
        .on_action(|_: &TakeBreak, cx| play::start_phone(cx))
        .on_action(|_: &HideAndSeek, cx| play::toggle_hide(cx))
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
        .tooltip("贴贴桌宠")
        .on_activate(OpenCompanion)
        .menu(build_menu)
        .build(cx)
}

fn build_menu(cx: &mut App) -> Vec<MenuItem> {
    let app = cx.global::<AppState>();
    let prefs = &app.save.preferences;
    let mode = prefs.display_mode;
    let typing_mode = prefs.typing_mode;
    let sweat_secs = prefs.typing_sweat_secs;
    let click_through = prefs.click_through;
    let patrol = prefs.patrol_enabled;
    let muted = prefs.muted;
    let scale = prefs.scale;
    let pomodoro_action = app.reminders.pomodoro_action(prefs.pomodoro_mins);

    vec![
        MenuItem::submenu(Menu::new("键盘同步").items([
            MenuItem::action("关闭", TypingOff).checked(typing_mode == TypingMode::Off),
            MenuItem::action("单熊键盘", TypingSolo).checked(typing_mode == TypingMode::Solo),
            MenuItem::action("双熊共用", TypingDuo).checked(typing_mode == TypingMode::DuoShared),
            MenuItem::separator(),
            MenuItem::action("键盘朝小熊", FaceBear)
                .checked(prefs.keyboard_facing == KeyboardFacing::Bear),
            MenuItem::action("键盘朝我", FaceViewer)
                .checked(prefs.keyboard_facing == KeyboardFacing::Viewer),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("流汗时长").items([
                MenuItem::action("15 秒", Sweat15s).checked(sweat_secs == 15),
                MenuItem::action("30 秒", Sweat30s).checked(sweat_secs == 30),
                MenuItem::action("60 秒", Sweat60s).checked(sweat_secs == 60),
                MenuItem::action("关闭流汗", SweatOff).checked(sweat_secs == 0),
            ])),
        ])),
        MenuItem::submenu(Menu::new("显示角色").items([
            MenuItem::action(DisplayMode::Dual.label(), ModeDual)
                .checked(mode == DisplayMode::Dual),
            MenuItem::action(DisplayMode::YierOnly.label(), ModeYierOnly)
                .checked(mode == DisplayMode::YierOnly),
            MenuItem::action(DisplayMode::BubuOnly.label(), ModeBubuOnly)
                .checked(mode == DisplayMode::BubuOnly),
        ])),
        MenuItem::submenu(Menu::new("互动").items([
            MenuItem::action("摸头", PatBears),
            MenuItem::action("一起摸鱼", TakeBreak),
            MenuItem::action(if app.play.hiding() { "叫一二回来" } else { "捉迷藏" }, HideAndSeek)
                .disabled(mode == DisplayMode::BubuOnly || click_through),
            MenuItem::action("双熊抱抱", TriggerDuoHug)
                .disabled(mode != DisplayMode::Dual || app.duo_overlay.is_some()),
            MenuItem::separator(),
            MenuItem::action("珍珠奶茶", FeedMilkTea),
            MenuItem::action("草莓蛋糕", FeedStrawberryCake),
            MenuItem::action("冰镇西瓜", FeedWatermelon),
        ])),
        MenuItem::action(
            format!("{pomodoro_action}专注"),
            TogglePomodoro,
        ),
        MenuItem::separator(),
        MenuItem::action("鼠标穿透", ToggleClickThrough).checked(click_through),
        MenuItem::action("自由漫步", TogglePatrol).checked(patrol),
        MenuItem::action("暂停闲聊和自动互动", ToggleMuted).checked(muted),
        MenuItem::submenu(Menu::new("缩放").items([
            MenuItem::action("75%", Scale75).checked((scale - 0.75).abs() < 0.05),
            MenuItem::action("100%", Scale100).checked((scale - 1.0).abs() < 0.05),
            MenuItem::action("125%", Scale125).checked((scale - 1.25).abs() < 0.05),
            MenuItem::action("150%", Scale150).checked((scale - 1.5).abs() < 0.05),
        ])),
        MenuItem::action("复位到任务栏", ResetPositions),
        MenuItem::separator(),
        MenuItem::action("打开面板", OpenCompanion),
        MenuItem::action("退出", QuitApp),
    ]
}
