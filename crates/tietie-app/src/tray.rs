//! Windows 11 原生系统托盘集成（极简直达菜单，免打开主面板即可完成全部操作）。

use gpui_kit::{App, Menu, MenuItem, actions};
use tietie_assets::load_tray_icon_rgba;
use tietie_core::{DisplayMode, KeyboardFacing, PackId, SnackKind, TypingMode};

use crate::platform::NativeTray;
use crate::play;
use crate::pocket;
use crate::state::{self, AppState};

actions!(
    tietie_tray,
    [
        OpenCompanion,
        TogglePocket,
        ToggleClickThrough,
        TogglePatrol,
        ToggleMuted,
        ToggleMusicGroove,
        ToggleEnvAwareness,
        PackYierBubu,
        PackLuluLumei,
        PackNailong,
        PackMaltese,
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
        TakeNap,
        HideAndSeek,
        FeedMilkTea,
        FeedStrawberryCake,
        FeedWatermelon,
        TriggerDuoHug,
        TriggerDuoDance,
        TogglePomodoro,
        Scale75,
        Scale100,
        Scale125,
        Scale150,
        ResetPositions,
        QuitApp,
    ]
);

pub fn install_tray(cx: &mut App) -> anyhow::Result<NativeTray> {
    cx.on_action(|_: &OpenCompanion, cx| state::open_or_focus_companion(cx))
        .on_action(|_: &TogglePocket, cx| pocket::toggle_pocket_window(cx))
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
        .on_action(|_: &ToggleMusicGroove, cx| {
            let next = !cx.global::<AppState>().save.preferences.music_groove_enabled;
            state::set_music_groove_enabled(next, cx);
        })
        .on_action(|_: &ToggleEnvAwareness, cx| {
            let next = !cx.global::<AppState>().save.preferences.env_awareness_enabled;
            state::set_env_awareness_enabled(next, cx);
        })
        .on_action(|_: &PackYierBubu, cx| state::set_active_pack(PackId::YierBubu, cx))
        .on_action(|_: &PackLuluLumei, cx| state::set_active_pack(PackId::LuluLumei, cx))
        .on_action(|_: &PackNailong, cx| state::set_active_pack(PackId::Nailong, cx))
        .on_action(|_: &PackMaltese, cx| state::set_active_pack(PackId::Maltese, cx))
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
        .on_action(|_: &TakeNap, cx| play::start_nap(cx))
        .on_action(|_: &HideAndSeek, cx| play::toggle_hide(cx))
        .on_action(|_: &FeedMilkTea, cx| state::feed_snack_kind(SnackKind::MilkTea, cx))
        .on_action(|_: &FeedStrawberryCake, cx| {
            state::feed_snack_kind(SnackKind::StrawberryCake, cx)
        })
        .on_action(|_: &FeedWatermelon, cx| state::feed_snack_kind(SnackKind::Watermelon, cx))
        .on_action(|_: &TriggerDuoHug, cx| state::trigger_duo_hug(cx))
        .on_action(|_: &TriggerDuoDance, cx| state::trigger_duo_dance(cx))
        .on_action(|_: &TogglePomodoro, cx| state::toggle_pomodoro(cx))
        .on_action(|_: &Scale75, cx| state::set_pet_scale(0.75, cx))
        .on_action(|_: &Scale100, cx| state::set_pet_scale(1.0, cx))
        .on_action(|_: &Scale125, cx| state::set_pet_scale(1.25, cx))
        .on_action(|_: &Scale150, cx| state::set_pet_scale(1.5, cx))
        .on_action(|_: &ResetPositions, cx| state::reset_positions(cx))
        .on_action(|_: &QuitApp, cx| state::quit_app(cx));

    let assets_root = cx.global::<AppState>().assets_root.clone();
    let icon_rgba = load_tray_icon_rgba(&assets_root, 32);

    NativeTray::new(
        icon_rgba,
        32,
        32,
        "贴贴桌宠",
        OpenCompanion,
        build_menu,
        state::on_session_unlocked,
        cx,
    )
}

fn build_menu(cx: &mut App) -> Vec<MenuItem> {
    let app = cx.global::<AppState>();
    let prefs = &app.save.preferences;
    let pack = prefs.active_pack;
    let solo = pack.is_solo();
    let mode = pack.effective_display_mode(prefs.display_mode);
    let typing_mode = pack.effective_typing_mode(prefs.typing_mode);
    let sweat_secs = prefs.typing_sweat_secs;
    let click_through = prefs.click_through;
    let patrol = prefs.patrol_enabled;
    let muted = prefs.muted;
    let music_groove = prefs.music_groove_enabled;
    let env_awareness = prefs.env_awareness_enabled;
    let pocket_count = app.pocket.len();
    let scale = prefs.scale;
    let pomodoro_action = app.reminders.pomodoro_action(prefs.pomodoro_mins);
    let slot_a_name = pack.slot_name(tietie_core::BearKind::Yier);

    let mut items = vec![
        MenuItem::submenu(Menu::new(format!("切换形象 · {}", pack.short_label())).items([
            MenuItem::action("一二 & 布布", PackYierBubu).checked(pack == PackId::YierBubu),
            MenuItem::action("噜噜 & 噜妹", PackLuluLumei).checked(pack == PackId::LuluLumei),
            MenuItem::action("奶龙（单宠）", PackNailong).checked(pack == PackId::Nailong),
            MenuItem::action("线条小狗（小白 & 小金毛）", PackMaltese)
                .checked(pack == PackId::Maltese),
        ])),
        MenuItem::submenu(Menu::new("键盘同步").items([
            MenuItem::action("关闭", TypingOff).checked(typing_mode == TypingMode::Off),
            MenuItem::action("单宠键盘", TypingSolo).checked(typing_mode == TypingMode::Solo),
            MenuItem::action("双宠共用", TypingDuo)
                .checked(typing_mode == TypingMode::DuoShared)
                .disabled(solo),
            MenuItem::separator(),
            MenuItem::action("键盘朝桌宠", FaceBear)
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
    ];
    if !solo {
        items.push(MenuItem::submenu(Menu::new("显示角色").items([
            MenuItem::action(pack.mode_label(DisplayMode::Dual), ModeDual)
                .checked(mode == DisplayMode::Dual),
            MenuItem::action(pack.mode_label(DisplayMode::YierOnly), ModeYierOnly)
                .checked(mode == DisplayMode::YierOnly),
            MenuItem::action(pack.mode_label(DisplayMode::BubuOnly), ModeBubuOnly)
                .checked(mode == DisplayMode::BubuOnly),
        ])));
    }
    items.extend([
        MenuItem::submenu(Menu::new("互动").items([
            MenuItem::action("摸头", PatBears),
            MenuItem::action("一起摸鱼", TakeBreak),
            MenuItem::action("一起小睡", TakeNap),
            MenuItem::action(
                if app.play.hiding() {
                    format!("叫{slot_a_name}回来")
                } else {
                    "捉迷藏".to_string()
                },
                HideAndSeek,
            )
            .disabled(solo || mode == DisplayMode::BubuOnly || click_through),
            MenuItem::action("贴贴抱抱", TriggerDuoHug)
                .disabled(solo || mode != DisplayMode::Dual || app.duo_overlay.is_some()),
            MenuItem::action("一起蹦迪", TriggerDuoDance)
                .disabled(solo || mode != DisplayMode::Dual || app.duo_overlay.is_some()),
            MenuItem::separator(),
            MenuItem::action("珍珠奶茶", FeedMilkTea),
            MenuItem::action("草莓蛋糕", FeedStrawberryCake),
            MenuItem::action("冰镇西瓜", FeedWatermelon),
        ])),
        MenuItem::action(format!("{pomodoro_action}专注"), TogglePomodoro),
        MenuItem::action(
            if pocket_count > 0 {
                format!("随身中转兜 ({pocket_count})")
            } else {
                "随身中转兜".to_string()
            },
            TogglePocket,
        ),
        MenuItem::separator(),
        MenuItem::action("音乐踩点律动", ToggleMusicGroove).checked(music_groove),
        MenuItem::action("桌面环境共鸣", ToggleEnvAwareness).checked(env_awareness),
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
    ]);
    items
}
