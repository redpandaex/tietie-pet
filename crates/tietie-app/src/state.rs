//! 应用级全局状态与多窗口协调器（单熊浮窗、双熊合体贴贴窗、双熊共用键盘窗、
//! 自定义标题栏伴生面板、系统托盘以及后台番茄钟/喝水轻提醒与自然离线成长）。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::{
    App, Bounds, Entity, Global, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, base::Root, point, prelude::*, px, size,
    transparent_black,
};
use tietie_assets::load_tray_icon_rgba;
use tietie_core::{
    AppCategory, BearKind, DisplayMode, DuoSceneKind, KeyboardFacing, PackId, PetConfig,
    SnackKind, TypingMode, WorkArea,
};
use tietie_memory::{JsonProfileStore, ProfileStore, SaveState};

use crate::companion::CompanionView;
use crate::duo_overlay::DuoOverlayView;
use crate::overlay::{PetOverlayView, SOLO_TYPING_BASE_W};
use crate::platform::{self, MusicEnvMonitor, NativeTray, NativeWindowHandle, RawKeyboardMonitor};
use crate::play::{self, PlayState};
use crate::pocket::{self, PocketState};
use crate::quick_menu::{QUICK_MENU_H, QUICK_MENU_W, QuickMenuView};
use crate::sprites::SpriteCache;
use crate::typing_duo_overlay::{DUO_TYPING_BASE_H, DUO_TYPING_BASE_W, DuoTypingOverlayView};

pub struct OverlaySlot {
    pub window: WindowHandle<PetOverlayView>,
    pub native_handle: Option<NativeWindowHandle>,
    pub center_x: f32,
    pub floor_distance: f32,
}

pub struct DuoSlot {
    pub window: WindowHandle<DuoOverlayView>,
    pub native_handle: Option<NativeWindowHandle>,
    pub scene: DuoSceneKind,
    pub anchor_center_x: f32,
    pub work_area: WorkArea,
}

pub struct DuoTypingSlot {
    pub window: WindowHandle<DuoTypingOverlayView>,
    pub native_handle: Option<NativeWindowHandle>,
}

#[derive(Clone)]
pub struct CompanionSlot {
    pub window: WindowHandle<Root>,
    pub view: Entity<CompanionView>,
}

#[derive(Debug, Clone, Copy)]
pub struct ReminderRuntime {
    pub pomodoro_running: bool,
    pub pomodoro_remaining_secs: u32,
    pub water_elapsed_secs: u32,
    pub passive_accum_secs: u32,
}

impl ReminderRuntime {
    pub fn pomodoro_action(&self, minutes: u32) -> &'static str {
        if self.pomodoro_running {
            "暂停"
        } else if (1..minutes.max(1) * 60).contains(&self.pomodoro_remaining_secs) {
            "继续"
        } else {
            "开始"
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProximityAction {
    None,
    Greet,
    MergeHug(f32),
}

#[derive(Debug, Default)]
pub struct EnvRuntime {
    pub last_track_key: Option<String>,
    pub last_track_announced_at: Option<Instant>,
    pub was_overheating: bool,
    pub was_low_battery: bool,
    pub was_charging: bool,
    pub was_meeting: bool,
    pub last_unlock_caught_at: Option<Instant>,
}

pub struct AppState {
    pub assets_root: PathBuf,
    pub store: JsonProfileStore,
    pub save: SaveState,
    pub sprites: SpriteCache,
    /// 已加载角色包缓存，热切换角色包时零卡顿复用 GPU 帧纹理。
    pub sprite_packs: HashMap<PackId, SpriteCache>,
    pub raw_keyboard: RawKeyboardMonitor,
    pub music_env: MusicEnvMonitor,
    pub pocket: PocketState,
    pub env_runtime: EnvRuntime,
    pub overlays: HashMap<BearKind, OverlaySlot>,
    pub pending_overlays: HashSet<BearKind>,
    pub duo_overlay: Option<DuoSlot>,
    pub opening_duo_overlay: bool,
    pub duo_overlay_seq: u64,
    pub duo_typing: Option<DuoTypingSlot>,
    pub opening_duo_typing: bool,
    pub duo_typing_seq: u64,
    pub companion: Option<CompanionSlot>,
    pub opening_companion: bool,
    pub quick_menu: Option<WindowHandle<QuickMenuView>>,
    pub quick_menu_seq: u64,
    pub tray: Option<NativeTray>,
    pub pet_config: PetConfig,
    pub reminders: ReminderRuntime,
    pub desk_snack: Option<(SnackKind, Instant)>,
    pub play: PlayState,
    /// 存档可写守卫：若既有 profile.json 解析失败则保留原件，避免自动保存静默覆写。
    pub can_persist_profile: bool,
    /// 存档脏标记：由 1Hz 后台时钟聚合落盘，退出时立即 flush，避免高频互动阻塞 UI 线程。
    pub profile_dirty: bool,
    /// 双熊贴贴冷却（避免连续反复合体）
    pub last_tietie_epoch_ms: u128,
}

impl Global for AppState {}

impl AppState {
    pub fn init(assets_root: PathBuf) -> anyhow::Result<Self> {
        let store = JsonProfileStore::new(JsonProfileStore::default_app_path());
        let (mut save, can_persist_profile) = match store.load() {
            Ok(loaded) => (loaded, true),
            Err(err) => {
                log::error!(
                    "failed to load profile at {}, keeping original file untouched: {err:#}",
                    store.path().display()
                );
                (SaveState::default(), false)
            }
        };
        // 安全保护：每次启动默认关闭鼠标穿透，避免用户找不到关闭入口
        save.preferences.click_through = false;
        let clamped_scale = save.preferences.scale.clamp(0.75, 1.5);
        save.preferences.scale = clamped_scale;
        let pomodoro_mins = save.preferences.pomodoro_mins.clamp(5, 90);
        save.preferences.pomodoro_mins = pomodoro_mins;
        let active_pack = save.preferences.active_pack;
        save.preferences.display_mode =
            active_pack.effective_display_mode(save.preferences.display_mode);
        save.preferences.typing_mode =
            active_pack.effective_typing_mode(save.preferences.typing_mode);
        if save.preferences.typing_mode == TypingMode::DuoShared && !active_pack.is_solo() {
            save.preferences.display_mode = DisplayMode::Dual;
        }

        let mut pet_config = PetConfig::default();
        pet_config.window_size = (180.0 * clamped_scale).round();
        pet_config.floor_overlap = (pet_config.window_size * 0.068).round();

        let sprites = SpriteCache::load_for_pack(&assets_root, active_pack)?;
        let mut sprite_packs = HashMap::new();
        sprite_packs.insert(active_pack, sprites.clone());
        let raw_keyboard = RawKeyboardMonitor::start();
        raw_keyboard.set_sweat_threshold_secs(save.preferences.typing_sweat_secs);
        raw_keyboard.set_enabled(save.preferences.typing_mode.is_active());
        let music_env = MusicEnvMonitor::start(
            save.preferences.music_groove_enabled,
            save.preferences.env_awareness_enabled,
        );

        Ok(Self {
            assets_root,
            store,
            save,
            sprites,
            sprite_packs,
            raw_keyboard,
            music_env,
            pocket: PocketState::new(),
            env_runtime: EnvRuntime::default(),
            overlays: HashMap::new(),
            pending_overlays: HashSet::new(),
            duo_overlay: None,
            opening_duo_overlay: false,
            duo_overlay_seq: 0,
            duo_typing: None,
            opening_duo_typing: false,
            duo_typing_seq: 0,
            companion: None,
            opening_companion: false,
            quick_menu: None,
            quick_menu_seq: 0,
            tray: None,
            pet_config,
            desk_snack: None,
            play: PlayState::new(),
            reminders: ReminderRuntime {
                pomodoro_running: false,
                pomodoro_remaining_secs: pomodoro_mins * 60,
                water_elapsed_secs: 0,
                passive_accum_secs: 0,
            },
            can_persist_profile,
            profile_dirty: false,
            last_tietie_epoch_ms: 0,
        })
    }

    pub fn save_profile(&mut self) {
        if !self.can_persist_profile {
            return;
        }
        self.profile_dirty = true;
    }

    pub fn flush_profile_if_dirty(&mut self) {
        if !self.can_persist_profile || !self.profile_dirty {
            return;
        }
        self.profile_dirty = false;
        if let Err(err) = self.store.save(&self.save) {
            log::warn!("failed to persist tietie profile: {err}");
        }
    }
}

fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// 启动每秒后台轻时钟：驱动离线番茄钟、定时喝水提醒与每分钟自然状态演化。
pub fn start_background_ticker(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            cx.update(tick_background_second);
        }
    })
    .detach();
}

fn tick_background_second(cx: &mut App) {
    play::tick_second(cx);
    let mut should_refresh_panels = false;
    let mut should_refresh_tray = false;
    let mut pomodoro_completed_mins: Option<u32> = None;
    let mut trigger_water_reminder = false;
    let mut run_minute_growth = false;

    {
        let state = cx.global_mut::<AppState>();
        // 桌边点心动画超过 12 秒自动清空，避免打字浮窗空转维持 60Hz 刷新。
        if let Some((_, fed_at)) = state.desk_snack
            && fed_at.elapsed() >= Duration::from_secs(12)
        {
            state.desk_snack = None;
        }
        if state.reminders.pomodoro_running {
            if state.reminders.pomodoro_remaining_secs > 1 {
                state.reminders.pomodoro_remaining_secs -= 1;
                should_refresh_panels = true;
            } else {
                let mins = state.save.preferences.pomodoro_mins.max(1);
                state.reminders.pomodoro_running = false;
                state.reminders.pomodoro_remaining_secs = mins * 60;
                state.save.growth.record_pomodoro_complete(mins);
                state.save_profile();
                pomodoro_completed_mins = Some(mins);
                should_refresh_panels = true;
                should_refresh_tray = true;
            }
        }

        let water_mins = state.save.preferences.water_reminder_mins;
        if water_mins > 0 {
            state.reminders.water_elapsed_secs += 1;
            if state.reminders.water_elapsed_secs >= water_mins * 60 {
                state.reminders.water_elapsed_secs = 0;
                trigger_water_reminder = true;
            }
        } else {
            state.reminders.water_elapsed_secs = 0;
        }

        state.reminders.passive_accum_secs += 1;
        if state.reminders.passive_accum_secs >= 60 {
            state.reminders.passive_accum_secs = 0;
            run_minute_growth = true;
        }
    }

    if run_minute_growth {
        let windows: Vec<WindowHandle<PetOverlayView>> = cx
            .global::<AppState>()
            .overlays
            .values()
            .map(|s| s.window)
            .collect();
        let any_sleeping = windows.iter().any(|w| {
            w.read_with(cx, |view, _| view.is_sleeping())
                .unwrap_or(false)
        });
        {
            let state = cx.global_mut::<AppState>();
            let focus_running = state.reminders.pomodoro_running;
            state
                .save
                .growth
                .tick_one_minute(any_sleeping, focus_running);
            state.save_profile();
        }
        should_refresh_panels = true;
    }

    if let Some(mins) = pomodoro_completed_mins {
        notify_bears_reminder(
            format!("{mins} 分钟专注达成！起身伸个懒腰吧~"),
            format!("{mins} 分钟专注完成，休息 5 分钟"),
            cx,
        );
    } else if trigger_water_reminder {
        notify_bears_reminder(
            "咕嘟咕嘟，记得喝口温水哦~".to_string(),
            "喝水护眼时间到，抬头看看远处吧".to_string(),
            cx,
        );
    } else {
        check_music_and_env_events(cx);
    }

    if should_refresh_tray {
        refresh_companion_and_tray(cx);
    } else if should_refresh_panels {
        refresh_panels(cx);
    }

    cx.global_mut::<AppState>().flush_profile_if_dirty();
}

fn check_music_and_env_events(cx: &mut App) {
    let (pack, env_enabled, music_enabled, muted, pomodoro_running, env, music) = {
        let state = cx.global::<AppState>();
        (
            state.save.preferences.active_pack,
            state.save.preferences.env_awareness_enabled,
            state.save.preferences.music_groove_enabled,
            state.save.preferences.muted,
            state.reminders.pomodoro_running,
            state.music_env.env_snapshot(),
            state.music_env.music_snapshot(),
        )
    };

    let mut reaction: Option<(String, String)> = None;
    let in_meeting = env_enabled && env.foreground_category == AppCategory::MeetingOrRecording;

    {
        let rt = &mut cx.global_mut::<AppState>().env_runtime;
        if env_enabled {
            // 1. 会议/录屏防社死潜伏（仅进入瞬间轻提醒一次）
            if in_meeting && !rt.was_meeting && !muted {
                let name_a = pack.slot_name(BearKind::Yier);
                reaction = Some((
                    format!("嘘，检测到会议/录屏，{name_a}乖乖静音啦🤫"),
                    "会议模式已静音，专心开会吧🤫".to_string(),
                ));
            }
            rt.was_meeting = in_meeting;

            // 2. CPU 持续高负载发烫提醒
            if env.overheating && !rt.was_overheating && !muted && !in_meeting {
                reaction = Some((
                    "电脑风扇起飞啦，好热好热！".to_string(),
                    "CPU 快烤熟了，歇口气吧！".to_string(),
                ));
            }
            rt.was_overheating = env.overheating;

            // 3. 笔记本低电量 / 恢复插电提醒
            if env.low_battery && !rt.was_low_battery && !muted && !in_meeting {
                let pct = env.battery_percent.unwrap_or(15);
                reaction = Some((
                    format!("电量只剩 {pct}% 啦，快插电不然我要睡着了~"),
                    format!("电量 {pct}% 告急，记得接电源哦！"),
                ));
            } else if rt.was_low_battery && env.battery_charging && !rt.was_charging && !muted && !in_meeting {
                reaction = Some((
                    "插上电啦，满血复活！".to_string(),
                    "电力恢复，继续陪你~".to_string(),
                ));
            }
            rt.was_low_battery = env.low_battery;
            rt.was_charging = env.battery_charging;
        } else {
            rt.was_meeting = false;
            rt.was_overheating = false;
            rt.was_low_battery = false;
        }

        // 4. 切歌时轻声报歌名（节流 ≥ 18 秒，会议/专注/静默时不打扰）
        if reaction.is_none()
            && music_enabled
            && music.active
            && music.media_playing
            && !muted
            && !pomodoro_running
            && !in_meeting
            && let Some(label) = music.track_label()
        {
            let changed = rt.last_track_key.as_deref() != Some(label.as_str());
            let cooled = rt
                .last_track_announced_at
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(18));
            if changed && cooled {
                rt.last_track_key = Some(label.clone());
                rt.last_track_announced_at = Some(Instant::now());
                let vibe = if music.is_upbeat() {
                    format!("♪ 跟着《{label}》踩点摇摆！")
                } else {
                    format!("♪ 正在听《{label}》~")
                };
                reaction = Some((vibe, format!("♪ 《{label}》节奏不错~")));
            }
        }
    }

    if let Some((yier_msg, bubu_msg)) = reaction {
        notify_bears_reminder(yier_msg, bubu_msg, cx);
    }
}

/// 锁屏解锁事件回调：抓包小熊偷看手机！
pub fn on_session_unlocked(cx: &mut App) {
    let should_fire = {
        let state = cx.global_mut::<AppState>();
        let prefs = &state.save.preferences;
        let cooled = state
            .env_runtime
            .last_unlock_caught_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(30));
        if prefs.env_awareness_enabled && !prefs.muted && !state.reminders.pomodoro_running && cooled
        {
            state.env_runtime.last_unlock_caught_at = Some(Instant::now());
            true
        } else {
            false
        }
    };
    if !should_fire {
        return;
    }
    play::trigger_unlock_caught(cx);
    notify_bears_reminder(
        "哇你回来啦！我一直乖乖站岗呢~".to_string(),
        "咳咳…我们绝对没在偷看手机！".to_string(),
        cx,
    );
}

/// 在指定小熊（或双熊共用键盘窗）上显示自定义气泡。
pub fn show_bear_bubble(kind: BearKind, text: impl Into<String>, secs: f32, cx: &mut App) {
    let text = text.into();
    if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
        let _ = duo_typing.update(cx, |view, _, cx| {
            view.show_bubble(text, secs, cx);
        });
        return;
    }
    if let Some(window) = cx.global::<AppState>().overlays.get(&kind).map(|s| s.window) {
        let _ = window.update(cx, |view, _, cx| {
            view.show_custom_bubble(text, secs, cx);
        });
    } else if let Some(window) = cx
        .global::<AppState>()
        .overlays
        .values()
        .next()
        .map(|s| s.window)
    {
        let _ = window.update(cx, |view, _, cx| {
            view.show_custom_bubble(text, secs, cx);
        });
    }
}

fn notify_bears_reminder(yier_msg: String, bubu_msg: String, cx: &mut App) {
    if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
        let _ = duo_typing.update(cx, |view, _, cx| {
            view.show_bubble(yier_msg.clone(), 4.2, cx);
        });
        return;
    }

    let entries: Vec<(BearKind, WindowHandle<PetOverlayView>)> = cx
        .global::<AppState>()
        .overlays
        .iter()
        .map(|(k, s)| (*k, s.window))
        .collect();
    for (kind, window) in entries {
        let text = match kind {
            BearKind::Yier => yier_msg.clone(),
            BearKind::Bubu => bubu_msg.clone(),
        };
        let _ = window.update(cx, |view, _, cx| {
            view.show_reminder_bubble(text, cx);
        });
    }
}

/// 按当前 `DisplayMode` 同步开启或关闭一二/布布的透明浮窗，随后同步键盘打字模式状态。
pub fn sync_overlay_windows(cx: &mut App) {
    play::cancel_hide(cx);
    let pack = cx.global::<AppState>().save.preferences.active_pack;
    let mode = pack.effective_display_mode(cx.global::<AppState>().save.preferences.display_mode);
    if mode != DisplayMode::Dual && cx.global::<AppState>().duo_overlay.is_some() {
        close_duo_window_only(cx);
    }

    let (pet_config, pet_scale, typing_mode, click_through, patrol_enabled, sprites, raw_keyboard) = {
        let app = cx.global::<AppState>();
        (
            app.pet_config,
            app.save.preferences.scale.clamp(0.75, 1.5),
            app.save.preferences.typing_mode,
            app.save.preferences.click_through,
            app.save.preferences.patrol_enabled,
            app.sprites.clone(),
            app.raw_keyboard.clone(),
        )
    };
    let (work_area, _scale) = platform::primary_work_area_logical();

    for kind in [BearKind::Yier, BearKind::Bubu] {
        let should_show = mode.shows(kind);
        let (existing, pending) = {
            let app = cx.global::<AppState>();
            (
                app.overlays.get(&kind).map(|s| s.window),
                app.pending_overlays.contains(&kind),
            )
        };

        if should_show && existing.is_none() && !pending {
            let initial_x = if typing_mode == TypingMode::Solo {
                let solo_w = (SOLO_TYPING_BASE_W * pet_scale).round();
                let center_x = match kind {
                    BearKind::Yier => work_area.right() - solo_w * 1.5 - 28.0,
                    BearKind::Bubu => work_area.right() - solo_w * 0.5 - 14.0,
                };
                (center_x - pet_config.window_size * 0.5).max(work_area.left + 16.0)
            } else {
                let offset_from_right = match kind {
                    BearKind::Yier => pet_config.window_size * 1.95,
                    BearKind::Bubu => pet_config.window_size * 0.90,
                };
                (work_area.right() - offset_from_right).max(work_area.left + 24.0)
            };
            let initial_y = work_area.bottom() - pet_config.window_size + pet_config.floor_overlap;
            let bounds = Bounds::new(
                point(px(initial_x), px(initial_y)),
                size(px(pet_config.window_size), px(pet_config.window_size)),
            );

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                inactive_frame_interval: Some(Duration::from_millis(16)),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            };

            cx.global_mut::<AppState>().pending_overlays.insert(kind);
            let sprites_clone = sprites.clone();
            let kb_clone = raw_keyboard.clone();
            let open_task = cx.open_window(options, move |window, cx| {
                let native = platform::extract_native_handle(window);
                if let Some(handle) = native {
                    platform::configure_overlay_window(handle);
                    platform::set_click_through(handle, click_through);
                    let (_area, scale) = platform::work_area_for_window(handle);
                    platform::move_window_logical(handle, initial_x, initial_y, scale, true);
                }
                cx.new(|cx| {
                    PetOverlayView::new(
                        kind,
                        native,
                        sprites_clone,
                        kb_clone,
                        work_area,
                        initial_x,
                        pet_config,
                        pet_scale,
                        patrol_enabled,
                        click_through,
                        cx,
                    )
                })
            });
            cx.spawn(async move |cx| {
                let result = open_task.await;
                cx.update(|cx| {
                    cx.global_mut::<AppState>().pending_overlays.remove(&kind);
                    match result {
                        Ok(window_handle) => {
                            let (still_wanted, already_open, cur_typing, cur_click_through, cur_patrol, cur_scale, duo_active, hide_yier, hide_bubu) = {
                                let app = cx.global::<AppState>();
                                (
                                    app.save
                                        .preferences
                                        .active_pack
                                        .shows(app.save.preferences.display_mode, kind),
                                    app.overlays.contains_key(&kind),
                                    app.save.preferences.typing_mode,
                                    app.save.preferences.click_through,
                                    app.save.preferences.patrol_enabled,
                                    app.save.preferences.scale.clamp(0.75, 1.5),
                                    app.duo_typing.is_some() || app.duo_overlay.is_some(),
                                    kind == BearKind::Yier && app.play.hiding(),
                                    kind == BearKind::Bubu && app.play.sharing_phone(),
                                )
                            };
                            if !still_wanted || already_open {
                                let _ = window_handle.update(cx, |_, window, _| {
                                    window.remove_window();
                                });
                                return;
                            }
                            let native = window_handle
                                .read_with(cx, |view, _| view.native_handle())
                                .ok()
                                .flatten();
                            cx.global_mut::<AppState>().overlays.insert(
                                kind,
                                OverlaySlot {
                                    window: window_handle,
                                    native_handle: native,
                                    center_x: initial_x + pet_config.window_size * 0.5,
                                    floor_distance: 0.0,
                                },
                            );
                            if let Some(handle) = native {
                                platform::set_click_through(handle, cur_click_through);
                            }
                            let _ = window_handle.update(cx, |view, window, cx| {
                                view.set_click_through(cur_click_through, cx);
                                view.set_patrol_enabled(cur_patrol, cx);
                                if (cur_scale - pet_scale).abs() > 0.01 {
                                    view.set_scale(cur_scale, window, cx);
                                }
                                if duo_active {
                                    view.set_typing_solo(false, window, cx);
                                    view.set_paused_for_duo(true, cx);
                                } else {
                                    view.set_paused_for_duo(false, cx);
                                    view.set_typing_solo(cur_typing == TypingMode::Solo, window, cx);
                                }
                                if hide_bubu {
                                    view.sync_phone_hidden(true);
                                }
                            });
                            if (duo_active || hide_yier)
                                && let Some(handle) = native
                            {
                                platform::set_window_visible(handle, false);
                            }
                            refresh_companion_and_tray(cx);
                        }
                        Err(err) => {
                            log::error!("failed to open overlay window for {:?}: {err}", kind);
                        }
                    }
                });
            })
            .detach();
        } else if !should_show
            && let Some(slot) = cx.global_mut::<AppState>().overlays.remove(&kind)
        {
            let _ = slot.window.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    sync_typing_mode_windows(cx);
    refresh_companion_and_tray(cx);
}

/// 切换键盘同步打字模式（关闭 / 单宠独立键盘 / 双宠共用键盘），并与角色包及显示模式保持一致。
pub fn set_typing_mode(mode: TypingMode, cx: &mut App) {
    let mut need_sync_overlays = false;
    {
        let state = cx.global_mut::<AppState>();
        let pack = state.save.preferences.active_pack;
        let effective_mode = pack.effective_typing_mode(mode);
        let want_dual = effective_mode == TypingMode::DuoShared
            && state.save.preferences.display_mode != DisplayMode::Dual;
        if state.save.preferences.typing_mode == effective_mode && !want_dual {
            return;
        }
        state.save.preferences.typing_mode = effective_mode;
        if effective_mode == TypingMode::Off {
            state.desk_snack = None;
        }
        if effective_mode == TypingMode::DuoShared && !pack.is_solo() {
            state.save.preferences.display_mode = DisplayMode::Dual;
            need_sync_overlays = true;
        }
        state.raw_keyboard.set_enabled(effective_mode.is_active());
        state.save_profile();
    }
    if need_sync_overlays {
        sync_overlay_windows(cx);
    } else {
        sync_typing_mode_windows(cx);
        refresh_companion_and_tray(cx);
    }
}

/// 将所有浮窗与当前 `TypingMode` 对齐（双熊共用模式先建新窗成功后再隐藏单熊，避免开窗失败全部消失）。
pub fn sync_typing_mode_windows(cx: &mut App) {
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    let mode = cx.global::<AppState>().save.preferences.typing_mode;
    cx.global::<AppState>()
        .raw_keyboard
        .set_enabled(mode.is_active());

    if mode != TypingMode::Off && cx.global::<AppState>().duo_overlay.is_some() {
        close_duo_window_only(cx);
    }

    let overlay_slots: Vec<(WindowHandle<PetOverlayView>, Option<NativeWindowHandle>)> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| (s.window, s.native_handle))
        .collect();

    match mode {
        TypingMode::Off => {
            close_duo_typing_window(cx);
            for (window, native) in overlay_slots {
                let _ = window.update(cx, |view, window, cx| {
                    view.set_paused_for_duo(false, cx);
                    view.set_typing_solo(false, window, cx);
                });
                if let Some(handle) = native {
                    platform::set_window_visible(handle, true);
                }
            }
        }
        TypingMode::Solo => {
            close_duo_typing_window(cx);
            for (window, native) in overlay_slots {
                let _ = window.update(cx, |view, window, cx| {
                    view.set_paused_for_duo(false, cx);
                    view.set_typing_solo(true, window, cx);
                });
                if let Some(handle) = native {
                    platform::set_window_visible(handle, true);
                }
            }
        }
        TypingMode::DuoShared => {
            if cx.global::<AppState>().duo_typing.is_some() {
                hide_solo_overlays_for_duo(cx);
            } else {
                // 先异步建双熊共用键盘窗，成功后再隐藏单熊浮窗，避免开窗失败时全部消失
                open_duo_typing_window(cx);
            }
        }
    }
}

fn hide_solo_overlays_for_duo(cx: &mut App) {
    let overlay_slots: Vec<(WindowHandle<PetOverlayView>, Option<NativeWindowHandle>)> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| (s.window, s.native_handle))
        .collect();
    for (window, native) in overlay_slots {
        let _ = window.update(cx, |view, window, cx| {
            view.set_typing_solo(false, window, cx);
            view.set_paused_for_duo(true, cx);
        });
        if let Some(handle) = native {
            platform::set_window_visible(handle, false);
        }
    }
}

fn open_duo_typing_window(cx: &mut App) {
    let (scale, click_through, sprites, raw_keyboard, seq) = {
        let app = cx.global_mut::<AppState>();
        if app.duo_typing.is_some() || app.opening_duo_typing {
            return;
        }
        app.opening_duo_typing = true;
        app.duo_typing_seq = app.duo_typing_seq.wrapping_add(1);
        (
            app.save.preferences.scale.clamp(0.75, 1.5),
            app.save.preferences.click_through,
            app.sprites.clone(),
            app.raw_keyboard.clone(),
            app.duo_typing_seq,
        )
    };
    let (work_area, _) = platform::primary_work_area_logical();
    let w = (DUO_TYPING_BASE_W * scale).round();
    let h = (DUO_TYPING_BASE_H * scale).round();
    let x = (work_area.right() - w - 20.0).max(work_area.left + 16.0);
    let y = work_area.bottom() - h + (8.0 * scale).round();
    let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: Some(Duration::from_millis(16)),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    let open_task = cx.open_window(options, move |window, cx| {
        let native = platform::extract_native_handle(window);
        if let Some(handle) = native {
            platform::configure_overlay_window(handle);
            platform::set_click_through(handle, click_through);
            let (_area, dpi) = platform::work_area_for_window(handle);
            platform::move_window_logical(handle, x, y, dpi, true);
        }
        cx.new(|cx| {
            DuoTypingOverlayView::new(
                native,
                sprites,
                raw_keyboard,
                work_area,
                x,
                y,
                scale,
                click_through,
                cx,
            )
        })
    });
    cx.spawn(async move |cx| {
        let result = open_task.await;
        cx.update(|cx| {
            let still_wanted = {
                let app = cx.global_mut::<AppState>();
                app.opening_duo_typing = false;
                app.duo_typing_seq == seq
                    && app.duo_typing.is_none()
                    && app.save.preferences.typing_mode == TypingMode::DuoShared
            };
            match result {
                Ok(window_handle) if still_wanted => {
                    let native = window_handle
                        .read_with(cx, |view, _| view.native_handle())
                        .ok()
                        .flatten();
                    cx.global_mut::<AppState>().duo_typing = Some(DuoTypingSlot {
                        window: window_handle,
                        native_handle: native,
                    });
                    hide_solo_overlays_for_duo(cx);
                    refresh_companion_and_tray(cx);
                }
                Ok(window_handle) => {
                    let _ = window_handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                }
                Err(err) => {
                    log::error!("failed to open duo typing overlay window: {err}");
                    if still_wanted {
                        // 开窗失败时回退到单熊键盘，防止桌宠完全不可见
                        let state = cx.global_mut::<AppState>();
                        state.save.preferences.typing_mode = TypingMode::Solo;
                        state.save_profile();
                        sync_typing_mode_windows(cx);
                        refresh_companion_and_tray(cx);
                    }
                }
            }
        });
    })
    .detach();
}

fn close_duo_typing_window(cx: &mut App) {
    let slot = {
        let state = cx.global_mut::<AppState>();
        state.duo_typing_seq = state.duo_typing_seq.wrapping_add(1);
        state.opening_duo_typing = false;
        state.duo_typing.take()
    };
    if let Some(slot) = slot {
        let _ = slot.window.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
}

/// 触发双熊贴贴合体演出（`duo/hug` 抱抱或 `duo/snack` 分草莓蛋糕）。
pub fn start_duo_scene(
    scene: DuoSceneKind,
    anchor_center_x: Option<f32>,
    record_growth: bool,
    cx: &mut App,
) {
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    if cx.global::<AppState>().save.preferences.typing_mode != TypingMode::Off {
        if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
            let bubble = cx
                .global::<AppState>()
                .save
                .preferences
                .active_pack
                .duo_bubble_text(scene);
            let _ = duo_typing.update(cx, |view, _, cx| {
                view.show_bubble(bubble, 2.8, cx);
            });
            if record_growth {
                let state = cx.global_mut::<AppState>();
                state.save.growth.record_duo_scene(scene);
                state.save_profile();
            }
            refresh_companion_and_tray(cx);
            return;
        }
        // 单熊键盘模式下不打断打字布局，改为弹出暖心贴贴气泡
        let windows: Vec<WindowHandle<PetOverlayView>> = cx
            .global::<AppState>()
            .overlays
            .values()
            .map(|s| s.window)
            .collect();
        for window in windows {
            let _ = window.update(cx, |view, _, cx| view.on_duo_proximity_greet(cx));
        }
        if record_growth {
            let state = cx.global_mut::<AppState>();
            state.save.growth.record_duo_scene(scene);
            state.save_profile();
        }
        refresh_companion_and_tray(cx);
        return;
    }

    let can_merge = {
        let state = cx.global::<AppState>();
        state.save.preferences.display_mode == DisplayMode::Dual
            && state.overlays.len() == 2
            && state.duo_overlay.is_none()
            && !state.opening_duo_overlay
            && state.sprites.duo_clip(scene).is_some()
    };

    if !can_merge {
        if scene == DuoSceneKind::Hug {
            let windows: Vec<WindowHandle<PetOverlayView>> = cx
                .global::<AppState>()
                .overlays
                .values()
                .map(|s| s.window)
                .collect();
            for window in windows {
                let _ = window.update(cx, |view, _, cx| view.on_duo_proximity_greet(cx));
            }
        }
        return;
    }

    let (work_area, _) = platform::primary_work_area_logical();
    let (scale, click_through, sprites, mid_x, slots_to_hide) = {
        let state = cx.global::<AppState>();
        let default_mid = match (
            state.overlays.get(&BearKind::Yier),
            state.overlays.get(&BearKind::Bubu),
        ) {
            (Some(a), Some(b)) => (a.center_x + b.center_x) * 0.5,
            _ => work_area.right() - 240.0,
        };
        let mid = anchor_center_x.unwrap_or(default_mid);
        let slots: Vec<(WindowHandle<PetOverlayView>, Option<NativeWindowHandle>)> = state
            .overlays
            .values()
            .map(|s| (s.window, s.native_handle))
            .collect();
        (
            state.save.preferences.scale.clamp(0.75, 1.5),
            state.save.preferences.click_through,
            state.sprites.clone(),
            mid,
            slots,
        )
    };

    let duo_w = (268.0 * scale).round();
    let duo_h = (196.0 * scale).round();
    let floor_overlap = (12.0 * scale).round();
    let max_x = (work_area.right() - duo_w).max(work_area.left);
    let duo_x = (mid_x - duo_w * 0.5).clamp(work_area.left, max_x);
    let duo_y = work_area.bottom() - duo_h + floor_overlap;
    let bounds = Bounds::new(point(px(duo_x), px(duo_y)), size(px(duo_w), px(duo_h)));

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: Some(Duration::from_millis(16)),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    let seq = {
        let state = cx.global_mut::<AppState>();
        state.opening_duo_overlay = true;
        state.duo_overlay_seq = state.duo_overlay_seq.wrapping_add(1);
        state.duo_overlay_seq
    };

    // 先建合体演出窗，确认成功后再隐藏单熊与结算成长，防止开窗失败时两只熊全部消失
    let open_task = cx.open_window(options, move |window, cx| {
        let native = platform::extract_native_handle(window);
        if let Some(handle) = native {
            platform::configure_overlay_window(handle);
            platform::set_click_through(handle, click_through);
            let (_area, dpi_scale) = platform::work_area_for_window(handle);
            platform::move_window_logical(handle, duo_x, duo_y, dpi_scale, true);
        }
        cx.new(|cx| DuoOverlayView::new(scene, native, sprites, scale, click_through, cx))
    });
    cx.spawn(async move |cx| {
        let result = open_task.await;
        cx.update(|cx| {
            let still_valid = {
                let state = cx.global_mut::<AppState>();
                state.opening_duo_overlay = false;
                state.duo_overlay_seq == seq
                    && state.duo_overlay.is_none()
                    && state.save.preferences.display_mode == DisplayMode::Dual
                    && state.save.preferences.typing_mode == TypingMode::Off
                    && state.overlays.len() == 2
            };
            match result {
                Ok(window_handle) if still_valid => {
                    let native = window_handle
                        .read_with(cx, |view, _| view.native_handle())
                        .ok()
                        .flatten();
                    {
                        let state = cx.global_mut::<AppState>();
                        state.last_tietie_epoch_ms = now_epoch_ms();
                        if record_growth {
                            state.save.growth.record_duo_scene(scene);
                            state.save_profile();
                        }
                        state.duo_overlay = Some(DuoSlot {
                            window: window_handle,
                            native_handle: native,
                            scene,
                            anchor_center_x: duo_x + duo_w * 0.5,
                            work_area,
                        });
                    }
                    for (window, native_slot) in slots_to_hide {
                        let _ = window.update(cx, |view, _, cx| {
                            view.set_paused_for_duo(true, cx);
                        });
                        if let Some(handle) = native_slot {
                            platform::set_window_visible(handle, false);
                        }
                    }
                    refresh_companion_and_tray(cx);
                }
                Ok(window_handle) => {
                    let _ = window_handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                }
                Err(err) => {
                    log::error!("failed to open duo overlay window: {err}");
                }
            }
        });
    })
    .detach();
}

fn close_duo_window_only(cx: &mut App) {
    let slot = {
        let state = cx.global_mut::<AppState>();
        state.duo_overlay_seq = state.duo_overlay_seq.wrapping_add(1);
        state.opening_duo_overlay = false;
        state.duo_overlay.take()
    };
    if let Some(slot) = slot {
        let _ = slot.window.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
}

/// 结束双熊合体演出，平滑恢复一二与布布双浮窗并略微错开距离。
pub fn finish_duo_scene(cx: &mut App) {
    let duo = {
        let state = cx.global_mut::<AppState>();
        state.duo_overlay_seq = state.duo_overlay_seq.wrapping_add(1);
        state.opening_duo_overlay = false;
        state.duo_overlay.take()
    };
    let Some(duo) = duo else {
        return;
    };
    let _ = duo.window.update(cx, |_, window, _| {
        window.remove_window();
    });

    let (win_size, entries) = {
        let state = cx.global_mut::<AppState>();
        state.last_tietie_epoch_ms = now_epoch_ms();
        let entries: Vec<(BearKind, WindowHandle<PetOverlayView>)> = state
            .overlays
            .iter()
            .map(|(k, s)| (*k, s.window))
            .collect();
        (state.pet_config.window_size, entries)
    };

    let yier_x = duo.anchor_center_x - win_size * 0.96;
    let bubu_x = duo.anchor_center_x + win_size * 0.04;

    for (kind, window) in entries {
        let (target_x, msg) = match (kind, duo.scene) {
            (BearKind::Yier, DuoSceneKind::Hug) => (yier_x, "贴贴完好开心~"),
            (BearKind::Bubu, DuoSceneKind::Hug) => (bubu_x, "充满贴贴能量！"),
            (BearKind::Yier, DuoSceneKind::SnackShare) => (yier_x, "草莓蛋糕超满足！"),
            (BearKind::Bubu, DuoSceneKind::SnackShare) => (bubu_x, "下次再一起吃甜点~"),
            (BearKind::Yier, DuoSceneKind::Dance) => (yier_x, "♪ 刚刚跳得超开心~"),
            (BearKind::Bubu, DuoSceneKind::Dance) => (bubu_x, "♪ 下首歌继续一起摇！"),
        };
        let _ = window.update(cx, |view, _, cx| {
            view.resume_from_duo(duo.work_area, target_x, msg, cx);
        });
        if let Some(slot) = cx.global_mut::<AppState>().overlays.get_mut(&kind) {
            slot.center_x = target_x + win_size * 0.5;
            slot.floor_distance = 0.0;
        }
    }

    refresh_companion_and_tray(cx);
}

/// 切换防打扰鼠标穿透模式，并立即应用到全部单/双熊及键盘浮窗。
pub fn set_click_through(enabled: bool, cx: &mut App) {
    if enabled {
        play::cancel_hide(cx);
    }
    cx.global_mut::<AppState>().save.preferences.click_through = enabled;
    let slots: Vec<(WindowHandle<PetOverlayView>, Option<NativeWindowHandle>)> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| (s.window, s.native_handle))
        .collect();
    let duo_slot = cx
        .global::<AppState>()
        .duo_overlay
        .as_ref()
        .map(|d| (d.window, d.native_handle));
    let duo_typing_slot = cx
        .global::<AppState>()
        .duo_typing
        .as_ref()
        .map(|d| (d.window, d.native_handle));

    for (window, native) in slots {
        if let Some(handle) = native {
            platform::set_click_through(handle, enabled);
        }
        let _ = window.update(cx, |view, _, cx| {
            view.set_click_through(enabled, cx);
        });
    }

    if let Some((window, native)) = duo_slot {
        if let Some(handle) = native {
            platform::set_click_through(handle, enabled);
        }
        let _ = window.update(cx, |view, _, cx| {
            view.set_click_through(enabled, cx);
        });
    }

    if let Some((window, native)) = duo_typing_slot {
        if let Some(handle) = native {
            platform::set_click_through(handle, enabled);
        }
        let _ = window.update(cx, |view, _, cx| {
            view.set_click_through(enabled, cx);
        });
    }

    refresh_companion_and_tray(cx);
}

/// 切换自由漫步巡逻开关。
pub fn set_patrol_enabled(enabled: bool, cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        state.save.preferences.patrol_enabled = enabled;
        state.save_profile();
    }

    let windows: Vec<WindowHandle<PetOverlayView>> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| s.window)
        .collect();
    for window in windows {
        let _ = window.update(cx, |view, _, cx| {
            view.set_patrol_enabled(enabled, cx);
        });
    }

    refresh_companion_and_tray(cx);
}

/// 热切换桌宠角色包（一二 & 布布 / 噜噜 & 噜妹 / 奶龙 / 线条小狗），单宠包自动切为单宠显示与单宠键盘。
pub fn set_active_pack(pack: PackId, cx: &mut App) {
    let current = cx.global::<AppState>().save.preferences.active_pack;
    if current == pack {
        return;
    }
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    if cx.global::<AppState>().duo_overlay.is_some() {
        close_duo_window_only(cx);
    }

    let next_sprites = {
        let state = cx.global_mut::<AppState>();
        if let Some(cached) = state.sprite_packs.get(&pack).cloned() {
            cached
        } else {
            match SpriteCache::load_for_pack(&state.assets_root, pack) {
                Ok(loaded) => {
                    state.sprite_packs.insert(pack, loaded.clone());
                    loaded
                }
                Err(err) => {
                    log::error!("failed to load character pack {:?}: {err:#}", pack);
                    return;
                }
            }
        }
    };

    {
        let state = cx.global_mut::<AppState>();
        state.sprites = next_sprites.clone();
        state.save.preferences.active_pack = pack;
        if pack.is_solo() {
            state.save.preferences.display_mode = DisplayMode::YierOnly;
            if state.save.preferences.typing_mode == TypingMode::DuoShared {
                state.save.preferences.typing_mode = TypingMode::Solo;
            }
        } else if current.is_solo() {
            // 从单宠包切回双宠包时默认恢复双宠同屏，让用户一眼看到两位搭档
            state.save.preferences.display_mode = DisplayMode::Dual;
        }
        state.save_profile();
    }

    let overlay_windows: Vec<WindowHandle<PetOverlayView>> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| s.window)
        .collect();
    for window in overlay_windows {
        let sprites_clone = next_sprites.clone();
        let _ = window.update(cx, |view, _, cx| {
            view.set_sprites(sprites_clone, cx);
        });
    }

    if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
        let sprites_clone = next_sprites.clone();
        let _ = duo_typing.update(cx, |view, _, cx| {
            view.set_sprites(sprites_clone, cx);
        });
    }

    sync_overlay_windows(cx);
    let greet = if pack.is_solo() {
        format!("{}登场啦！", pack.title())
    } else {
        format!("{}来陪你啦~", pack.title())
    };
    show_bear_bubble(BearKind::Yier, greet, 2.8, cx);
}

/// 切换单/双宠显示模式（单宠包固定主宠；若当前为双宠共用键盘且切到单角色，自动同步切为单宠键盘）。
pub fn set_display_mode(mode: DisplayMode, cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        let effective = state.save.preferences.active_pack.effective_display_mode(mode);
        let need_downgrade_typing = effective != DisplayMode::Dual
            && state.save.preferences.typing_mode == TypingMode::DuoShared;
        if state.save.preferences.display_mode == effective && !need_downgrade_typing {
            return;
        }
        state.save.preferences.display_mode = effective;
        if need_downgrade_typing {
            state.save.preferences.typing_mode = TypingMode::Solo;
        }
        state.save_profile();
    }
    sync_overlay_windows(cx);
}

/// 按步进切换预设缩放档位（供 Ctrl + 滚轮免面板直接缩放使用）。
pub fn step_pet_scale(delta_steps: i32, cx: &mut App) {
    const STEPS: [f32; 4] = [0.75, 1.0, 1.25, 1.5];
    let current = cx.global::<AppState>().save.preferences.scale;
    let cur_idx = STEPS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (**a - current).abs().total_cmp(&(**b - current).abs()))
        .map(|(i, _)| i as i32)
        .unwrap_or(1);
    let next_idx = (cur_idx + delta_steps).clamp(0, (STEPS.len() - 1) as i32) as usize;
    set_pet_scale(STEPS[next_idx], cx);
}

/// 实时调整桌宠缩放比例（75% / 100% / 125% / 150%）。
pub fn set_pet_scale(scale: f32, cx: &mut App) {
    play::cancel_hide(cx);
    let clamped = scale.clamp(0.75, 1.5);
    if cx.global::<AppState>().duo_overlay.is_some() {
        finish_duo_scene(cx);
    }

    {
        let state = cx.global_mut::<AppState>();
        if (state.save.preferences.scale - clamped).abs() < 0.01 {
            return;
        }
        state.save.preferences.scale = clamped;
        state.pet_config.window_size = (180.0 * clamped).round();
        state.pet_config.floor_overlap = (state.pet_config.window_size * 0.068).round();
        state.save_profile();
    }

    let windows: Vec<WindowHandle<PetOverlayView>> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| s.window)
        .collect();
    for window in windows {
        let _ = window.update(cx, |view, window, cx| {
            view.set_scale(clamped, window, cx);
        });
    }

    if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
        let _ = duo_typing.update(cx, |view, window, cx| {
            view.set_scale(clamped, window, cx);
        });
    }

    refresh_companion_and_tray(cx);
}

pub fn set_muted(muted: bool, cx: &mut App) {
    if muted {
        play::cancel_hide(cx);
        play::dismiss_breaks(cx);
    }
    {
        let state = cx.global_mut::<AppState>();
        state.save.preferences.muted = muted;
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

pub fn set_music_groove_enabled(enabled: bool, cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        state.save.preferences.music_groove_enabled = enabled;
        state.music_env.set_music_enabled(enabled);
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

pub fn set_env_awareness_enabled(enabled: bool, cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        state.save.preferences.env_awareness_enabled = enabled;
        state.music_env.set_env_enabled(enabled);
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

pub fn set_water_reminder_mins(mins: u32, cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        state.save.preferences.water_reminder_mins = mins;
        state.reminders.water_elapsed_secs = 0;
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

pub fn set_keyboard_facing(facing: KeyboardFacing, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.save.preferences.keyboard_facing == facing {
        return;
    }
    state.save.preferences.keyboard_facing = facing;
    state.save_profile();
    refresh_companion_and_tray(cx);
}

/// 调整连续打字触发微汗的时长（0 表示关闭；常用档位 15 / 30 / 60 秒）。
pub fn set_typing_sweat_secs(secs: u32, cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        if state.save.preferences.typing_sweat_secs == secs {
            return;
        }
        state.save.preferences.typing_sweat_secs = secs;
        state.raw_keyboard.set_sweat_threshold_secs(secs);
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

pub fn set_pomodoro_mins(mins: u32, cx: &mut App) {
    let clamped = mins.clamp(5, 90);
    {
        let state = cx.global_mut::<AppState>();
        if state.save.preferences.pomodoro_mins == clamped {
            return;
        }
        state.save.preferences.pomodoro_mins = clamped;
        if !state.reminders.pomodoro_running {
            state.reminders.pomodoro_remaining_secs = clamped * 60;
        }
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

pub fn toggle_pomodoro(cx: &mut App) {
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    let (now_running, remaining_secs) = {
        let state = cx.global_mut::<AppState>();
        state.reminders.pomodoro_running = !state.reminders.pomodoro_running;
        if state.reminders.pomodoro_running && state.reminders.pomodoro_remaining_secs == 0 {
            state.reminders.pomodoro_remaining_secs =
                state.save.preferences.pomodoro_mins.max(1) * 60;
        }
        (
            state.reminders.pomodoro_running,
            state.reminders.pomodoro_remaining_secs,
        )
    };

    if now_running {
        let mins = remaining_secs.div_ceil(60);
        notify_bears_reminder(
            "我在旁边，陪你专心。".to_string(),
            format!("还有 {mins} 分钟，一起加油。"),
            cx,
        );
    } else {
        notify_bears_reminder(
            "先暂停歇口气吧~".to_string(),
            "专注已暂停，随时继续".to_string(),
            cx,
        );
    }
    refresh_companion_and_tray(cx);
}

pub fn reset_pomodoro(cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        state.reminders.pomodoro_running = false;
        state.reminders.pomodoro_remaining_secs =
            state.save.preferences.pomodoro_mins.max(1) * 60;
    }
    refresh_companion_and_tray(cx);
}

/// 将所有浮窗复位到主屏任务栏上方并置顶。
pub fn reset_positions(cx: &mut App) {
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    if cx.global::<AppState>().duo_overlay.is_some() {
        finish_duo_scene(cx);
    }

    let (work_area, _) = platform::primary_work_area_logical();

    if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
        let _ = duo_typing.update(cx, |view, _, cx| {
            view.reset_to_floor(work_area, cx);
        });
        return;
    }

    let (win_size, pet_scale, typing_mode) = {
        let app = cx.global::<AppState>();
        (
            app.pet_config.window_size,
            app.save.preferences.scale.clamp(0.75, 1.5),
            app.save.preferences.typing_mode,
        )
    };
    let entries: Vec<(BearKind, WindowHandle<PetOverlayView>)> = cx
        .global::<AppState>()
        .overlays
        .iter()
        .map(|(k, s)| (*k, s.window))
        .collect();

    for (kind, window) in entries {
        let target_x = if typing_mode == TypingMode::Solo {
            let solo_w = (SOLO_TYPING_BASE_W * pet_scale).round();
            let x = match kind {
                BearKind::Yier => work_area.right() - solo_w * 2.0 - 28.0,
                BearKind::Bubu => work_area.right() - solo_w - 14.0,
            };
            x.max(work_area.left + 16.0)
        } else {
            let offset = match kind {
                BearKind::Yier => win_size * 2.05,
                BearKind::Bubu => win_size * 0.98,
            };
            (work_area.right() - offset).max(work_area.left + 24.0)
        };
        let _ = window.update(cx, |view, _, cx| {
            view.reset_to_floor(work_area, target_x, cx);
        });
    }
}

/// 按种类投喂零食：常规双熊同屏下投喂草莓蛋糕自动触发专属「一起分草莓蛋糕」合体演出！
pub fn feed_snack_kind(snack: SnackKind, cx: &mut App) {
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    let (typing_mode, should_duo_cake) = {
        let state = cx.global_mut::<AppState>();
        state.save.growth.record_snack_kind(snack);
        state.save_profile();
        let tm = state.save.preferences.typing_mode;
        if tm.is_active() {
            state.desk_snack = Some((snack, Instant::now()));
        }
        let cake = tm == TypingMode::Off
            && snack == SnackKind::StrawberryCake
            && state.save.preferences.display_mode == DisplayMode::Dual
            && state.overlays.len() == 2
            && state.duo_overlay.is_none()
            && state.sprites.duo_clip(DuoSceneKind::SnackShare).is_some();
        (tm, cake)
    };

    if typing_mode == TypingMode::DuoShared
        && let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window)
    {
        let _ = duo_typing.update(cx, |view, _, cx| {
            view.show_bubble(
                format!("边敲键盘边吃{}~", snack.label()),
                2.8,
                cx,
            );
        });
        refresh_companion_and_tray(cx);
        return;
    }

    if let Some(duo) = cx.global::<AppState>().duo_overlay.as_ref().map(|d| d.window) {
        let _ = duo.update(cx, |view, _, cx| view.trigger_snack_reaction(snack, cx));
        refresh_companion_and_tray(cx);
        return;
    }

    if should_duo_cake && cx.global::<AppState>().overlays.values().all(|slot| {
        slot.window.read_with(cx, |view, _| view.can_play()).unwrap_or(false)
    }) {
        start_duo_scene(DuoSceneKind::SnackShare, None, false, cx);
        return;
    }

    let windows: Vec<WindowHandle<PetOverlayView>> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| s.window)
        .collect();
    for window in windows {
        let _ = window.update(cx, |view, _, cx| {
            view.trigger_snack_reaction(snack, cx);
        });
    }

    refresh_companion_and_tray(cx);
}

/// 从伴生面板或托盘主动触发双熊贴贴抱抱演出。
pub fn trigger_duo_hug(cx: &mut App) {
    start_duo_scene(DuoSceneKind::Hug, None, true, cx);
}

pub fn trigger_duo_dance(cx: &mut App) {
    start_duo_scene(DuoSceneKind::Dance, None, true, cx);
}

/// 从伴生面板触发摸头互动：当前可见角色一起回应，共享成长只累加一次。
pub fn pat_visible_bears(cx: &mut App) {
    play::cancel_hide(cx);
    play::dismiss_breaks(cx);
    if let Some(duo) = cx.global::<AppState>().duo_overlay.as_ref().map(|d| d.window) {
        let _ = duo.update(cx, |view, _, cx| view.trigger_pat_reaction(cx));
        record_pat(cx);
        return;
    }
    if let Some(duo_typing) = cx.global::<AppState>().duo_typing.as_ref().map(|d| d.window) {
        let _ = duo_typing.update(cx, |view, _, cx| {
            view.show_bubble("双熊码字能量 +100%！", 2.2, cx);
        });
        record_pat(cx);
        return;
    }

    let windows: Vec<WindowHandle<PetOverlayView>> = cx
        .global::<AppState>()
        .overlays
        .values()
        .map(|s| s.window)
        .collect();
    for window in windows {
        let _ = window.update(cx, |view, _, cx| {
            view.trigger_pat_reaction(cx);
        });
    }
    record_pat(cx);
}

/// 在光标附近弹出极简悬浮微菜单（右键桌宠触发，免打开主伴生面板即可直达全部核心功能）。
pub fn open_quick_menu_at_cursor(cx: &mut App) {
    close_quick_menu(cx);

    let (work_area, dpi, cursor_x, cursor_y) = if let Some(pt) = platform::cursor_pos_physical() {
        let (area, scale) = platform::work_area_for_point_physical(pt);
        let s = scale.max(0.5);
        (area, s, pt.x as f32 / s, pt.y as f32 / s)
    } else {
        let (area, scale) = platform::primary_work_area_logical();
        (
            area,
            scale.max(0.5),
            area.left + area.width * 0.5,
            area.top + area.height * 0.5,
        )
    };

    let min_x = work_area.left + 4.0;
    let max_x = (work_area.right() - QUICK_MENU_W - 4.0).max(min_x);
    let min_y = work_area.top + 4.0;
    let max_y = (work_area.bottom() - QUICK_MENU_H - 4.0).max(min_y);

    // 优先贴在光标右侧；若右侧空间不足则翻到光标左侧
    let preferred_x = if cursor_x + 8.0 + QUICK_MENU_W <= work_area.right() - 4.0 {
        cursor_x + 8.0
    } else {
        cursor_x - QUICK_MENU_W - 8.0
    };
    let menu_x = preferred_x.clamp(min_x, max_x).round();
    let menu_y = (cursor_y - QUICK_MENU_H * 0.5).clamp(min_y, max_y).round();

    let bounds = Bounds::new(
        point(px(menu_x), px(menu_y)),
        size(px(QUICK_MENU_W), px(QUICK_MENU_H)),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    let seq = {
        let state = cx.global_mut::<AppState>();
        state.quick_menu_seq = state.quick_menu_seq.wrapping_add(1);
        state.quick_menu_seq
    };
    let open_task = cx.open_window(options, move |window, cx| {
        if let Some(handle) = platform::extract_native_handle(window) {
            platform::configure_quick_menu_window(handle);
            platform::move_window_logical(handle, menu_x, menu_y, dpi, true);
        }
        platform::activate_control_window(window);
        cx.new(|cx| QuickMenuView::new(window, cx))
    });
    cx.spawn(async move |cx| {
        let result = open_task.await;
        cx.update(|cx| match result {
            Ok(handle) => {
                if cx.global::<AppState>().quick_menu_seq == seq {
                    cx.global_mut::<AppState>().quick_menu = Some(handle);
                } else {
                    let _ = handle.update(cx, |_, window, _| {
                        window.remove_window();
                    });
                }
            }
            Err(err) => {
                log::error!("failed to open quick menu window: {err}");
            }
        });
    })
    .detach();
}

pub fn close_quick_menu(cx: &mut App) {
    let handle = {
        let state = cx.global_mut::<AppState>();
        state.quick_menu_seq = state.quick_menu_seq.wrapping_add(1);
        state.quick_menu.take()
    };
    if let Some(handle) = handle {
        let _ = handle.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
}

/// 打开或激活伴生面板窗口（420×678 Win11 Mica 暖奶油双标签面板，托管在 `gpui-kit` Root 之下）。
pub fn open_or_focus_companion(cx: &mut App) {
    close_quick_menu(cx);

    if let Some(existing) = cx.global::<AppState>().companion.clone() {
        let activated = existing
            .window
            .update(cx, |_, window, cx| {
                platform::activate_control_window(window);
                existing.view.update(cx, |_, cx| cx.notify());
            })
            .is_ok();
        if activated {
            return;
        }
        cx.global_mut::<AppState>().companion = None;
    }

    if cx.global::<AppState>().opening_companion {
        return;
    }
    cx.global_mut::<AppState>().opening_companion = true;

    let bounds = Bounds::centered(None, size(px(420.0), px(678.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("贴贴桌宠 · 一二 & 布布".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_resizable: false,
        is_minimizable: true,
        window_background: WindowBackgroundAppearance::MicaBackdrop,
        ..Default::default()
    };

    let assets_root = cx.global::<AppState>().assets_root.clone();
    let built_view: Rc<RefCell<Option<Entity<CompanionView>>>> = Rc::new(RefCell::new(None));
    let built_view_clone = built_view.clone();
    let open_task = cx.open_window(options, move |window, cx| {
        if let Some(handle) = platform::extract_native_handle(window) {
            platform::configure_companion_window(
                handle,
                || load_tray_icon_rgba(&assets_root, 32),
                32,
                32,
            );
        }
        let view = cx.new(CompanionView::new);
        *built_view_clone.borrow_mut() = Some(view.clone());
        // 覆盖 gpui-component Root 默认不透明底色，保留 Win11 Mica 透景同时拥有完整组件根层
        cx.new(|cx| Root::new(view, window, cx).bg(transparent_black()))
    });
    cx.spawn(async move |cx| {
        let result = open_task.await;
        cx.update(|cx| {
            cx.global_mut::<AppState>().opening_companion = false;
            match result {
                Ok(window) => {
                    if let Some(view) = built_view.borrow_mut().take() {
                        cx.global_mut::<AppState>().companion =
                            Some(CompanionSlot { window, view });
                    }
                }
                Err(err) => {
                    log::error!("failed to open companion window: {err}");
                }
            }
        });
    })
    .detach();
}

/// 更新双熊坐标并检测是否靠近触发双熊合体贴贴（或轻问候回退）。
///
/// 注意：严禁在此处更新调用方自身窗口，避免重入 `PetOverlayView` panic。
pub fn report_overlay_position(
    kind: BearKind,
    center_x: f32,
    floor_distance: f32,
    can_greet: bool,
    cx: &mut App,
) -> ProximityAction {
    let decision = {
        let state = cx.global_mut::<AppState>();
        if let Some(slot) = state.overlays.get_mut(&kind) {
            slot.center_x = center_x;
            slot.floor_distance = floor_distance;
        }
        if !can_greet
            || state.play.hiding()
            || state.play.breaks.scene(Instant::now()).is_some()
            || state.overlays.len() < 2
            || state.duo_overlay.is_some()
            || state.save.preferences.typing_mode != TypingMode::Off
        {
            return ProximityAction::None;
        }
        let other_kind = match kind {
            BearKind::Yier => BearKind::Bubu,
            BearKind::Bubu => BearKind::Yier,
        };
        let other_window = state.overlays.get(&other_kind).map(|s| s.window);
        let now_ms = now_epoch_ms();
        if now_ms.saturating_sub(state.last_tietie_epoch_ms) < 18_000 {
            return ProximityAction::None;
        }

        let merge_threshold = state.pet_config.window_size * 0.66;
        if let (Some(a), Some(b)) =
            (state.overlays.get(&kind), state.overlays.get(&other_kind))
        {
            if a.floor_distance < 8.0
                && b.floor_distance < 8.0
                && (a.center_x - b.center_x).abs() < merge_threshold
            {
                let mid_x = (a.center_x + b.center_x) * 0.5;
                Some((
                    other_window,
                    state.sprites.duo_clip(DuoSceneKind::Hug).is_some(),
                    mid_x,
                    now_ms,
                ))
            } else {
                None
            }
        } else {
            None
        }
    };

    let Some((other_window, has_hug_clip, mid_x, now_ms)) = decision else {
        return ProximityAction::None;
    };
    // 另一只熊正在盖被子小睡、吃零食或被拎起时，不打断对方强行合体抱抱。
    if other_window.is_some_and(|w| {
        w.read_with(cx, |v, _| v.is_busy_for_auto_hug())
            .unwrap_or(false)
    }) {
        return ProximityAction::None;
    }
    cx.global_mut::<AppState>().last_tietie_epoch_ms = now_ms;
    if has_hug_clip {
        ProximityAction::MergeHug(mid_x)
    } else {
        if let Some(partner_window) = other_window {
            let _ = partner_window.update(cx, |v, _, cx| v.on_duo_proximity_greet(cx));
        }
        ProximityAction::Greet
    }
}

pub fn record_pat(cx: &mut App) {
    {
        let state = cx.global_mut::<AppState>();
        state.save.growth.record_pat();
        state.save_profile();
    }
    refresh_companion_and_tray(cx);
}

/// 仅刷新已打开的伴生面板与微菜单（用于 1Hz 番茄钟倒计时，避免每秒重建系统托盘）。
pub fn refresh_panels(cx: &mut App) {
    if let Some(companion) = cx.global::<AppState>().companion.clone() {
        let alive = companion
            .window
            .update(cx, |_, _, cx| {
                companion.view.update(cx, |_, cx| cx.notify());
            })
            .is_ok();
        if !alive {
            cx.global_mut::<AppState>().companion = None;
        }
    }
    if let Some(quick_menu) = cx.global::<AppState>().quick_menu {
        let alive = quick_menu.update(cx, |_, _, cx| cx.notify()).is_ok();
        if !alive {
            cx.global_mut::<AppState>().quick_menu = None;
        }
    }
}

pub fn refresh_companion_and_tray(cx: &mut App) {
    refresh_panels(cx);
    if let Some(tray) = cx.global::<AppState>().tray.clone() {
        let _ = tray.refresh_menu(cx);
    }
}

pub fn quit_app(cx: &mut App) {
    close_quick_menu(cx);
    pocket::close_pocket_window(cx);
    let state = cx.global_mut::<AppState>();
    state.raw_keyboard.set_enabled(false);
    state.save_profile();
    state.flush_profile_if_dirty();
    if let Some(tray) = cx.global::<AppState>().tray.clone() {
        let _ = tray.close(cx);
    }
    cx.quit();
}
