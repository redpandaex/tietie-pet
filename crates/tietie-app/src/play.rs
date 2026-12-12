//! 摸鱼小剧场和捉迷藏。耳朵使用独立的小浮窗，原来的桌宠保留自己的位置和停靠关系。

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "windows")]
use gpui::WindowsWindowBackground;
use gpui::{
    App, Bounds, Context, MouseButton, MouseDownEvent, ObjectFit, RenderImage, Window,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img, point, prelude::*, px, size,
};
use tietie_core::{BearKind, BreakClock, BreakPose, BreakScene, DisplayMode, TypingMode};

use crate::platform::{self, DockedWindowStatus, DockedWindowTarget, NativeWindowHandle};
use crate::sprites::PlayArt;
use crate::state::{self, AppState};

const ROUND_TIME: Duration = Duration::from_secs(25);
const NEXT_ROUND: Duration = Duration::from_secs(12 * 60);
// Win32 无标题浮窗的实际最小高度。把多余的透明区域留在耳朵上方。
const HIDDEN_HEIGHT: f32 = 30.0;

pub struct PlayState {
    pub breaks: BreakClock,
    pair_on_desktop: bool,
    round: Option<Round>,
    next_hide: Instant,
}

struct Round {
    window: WindowHandle<PeekView>,
    started: Instant,
    center_px: f32,
    mischief: bool,
    found: bool,
}

#[derive(Clone, Copy)]
pub enum Costume {
    Break(BreakScene),
    PointRight(bool),
}

impl PlayState {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            breaks: BreakClock::new(now),
            pair_on_desktop: false,
            round: None,
            next_hide: now + Duration::from_secs(6 * 60),
        }
    }

    pub fn hiding(&self) -> bool {
        self.round.is_some()
    }

    pub fn sharing_phone(&self) -> bool {
        self.pair_on_desktop && self.breaks.watching_phone()
    }

    pub fn hint(&self) -> Option<&'static str> {
        let round = self.round.as_ref()?;
        if round.found {
            return Some("找到一二啦！");
        }
        match round.started.elapsed().as_secs() {
            0..=3 => Some("嘘，找找一二的耳朵~"),
            5..=7 if round.mischief => Some("嘿嘿，刚才指反啦。"),
            15..=19 => Some("耳朵在那边动呢！"),
            _ => None,
        }
    }

    pub fn costume(&self, center_px: f32, paper_elapsed: Option<f32>) -> Option<Costume> {
        if let Some(round) = &self.round {
            let trick = round.mischief && round.started.elapsed() < Duration::from_secs(5);
            return (!round.found)
                .then_some(Costume::PointRight((round.center_px > center_px) ^ trick));
        }
        let scene = self.breaks.scene(Instant::now()).or_else(|| {
            paper_elapsed.map(|elapsed| BreakScene {
                pose: BreakPose::Paper,
                elapsed,
            })
        })?;
        Some(Costume::Break(scene))
    }
}

/// 只有手机在屏幕上时才逐帧检查是否恢复操作。
pub fn check_return(cx: &mut App) {
    if cx.global::<AppState>().play.breaks.watching_phone() {
        cx.global_mut::<AppState>()
            .play
            .breaks
            .check_return(Instant::now(), platform::idle_duration());
    }
}

pub fn tick_second(cx: &mut App) {
    let now = Instant::now();
    let app = cx.global::<AppState>();
    let prefs = &app.save.preferences;
    if app.play.hiding()
        || app.duo_overlay.is_some()
        || app.reminders.pomodoro_running
        || prefs.muted
        || app.quick_menu.is_some()
    {
        return;
    }
    let idle = platform::idle_duration();
    let can_hide = prefs.display_mode == DisplayMode::Dual
        && prefs.typing_mode == TypingMode::Off
        && !prefs.click_through
        && prefs.patrol_enabled
        && now >= app.play.next_hide
        && idle.is_some_and(|t| t < Duration::from_secs(45));
    if app.overlays.values().any(|s| {
        !s.window
            .read_with(cx, |v, _| v.can_play())
            .unwrap_or(false)
    }) {
        return;
    }
    if can_hide && app.play.breaks.scene(now).is_none() {
        cx.global_mut::<AppState>().play.next_hide = now + NEXT_ROUND;
        start_hide(cx, false);
    } else {
        let was_on_phone = app.play.breaks.watching_phone();
        cx.global_mut::<AppState>()
            .play
            .breaks
            .check_ambient(now, idle, platform::local_hour());
        if !was_on_phone && cx.global::<AppState>().play.breaks.watching_phone() {
            arrange_phone(cx);
        }
    }
}

fn arrange_phone(cx: &mut App) {
    let app = cx.global::<AppState>();
    let pair = app.save.preferences.typing_mode == TypingMode::Off
        && app.overlays.len() == 2
        && app.overlays.values().all(|s| {
            s.window
                .read_with(cx, |v, _| v.can_join_phone())
                .unwrap_or(false)
        });
    cx.global_mut::<AppState>().play.pair_on_desktop = pair;
}

pub fn start_phone(cx: &mut App) {
    cancel_hide(cx);
    if cx.global::<AppState>().duo_overlay.is_some() {
        state::finish_duo_scene(cx);
    }
    cx.global_mut::<AppState>()
        .play
        .breaks
        .start_phone(Instant::now(), true);
    arrange_phone(cx);
}

/// 返回相对于桌沿的插图，普通桌宠、独立键盘和双熊键盘共用动作。
pub fn figure(
    art: &PlayArt,
    kind: BearKind,
    costume: Costume,
    height: f32,
    shared: bool,
) -> gpui::Div {
    let (image, dx, dy, ratio) = match costume {
        Costume::PointRight(right) => {
            let frame = if right {
                &art.point_right
            } else {
                &art.point_left
            };
            (frame.clone(), 0.0, 0.0, 0.85)
        }
        Costume::Break(scene) => {
            let t = scene.elapsed;
            let (x, y) = match scene.pose {
                BreakPose::Phone => (0.0, (t * 4.3).sin().abs() * 0.018),
                BreakPose::Caught => (
                    0.012 * (t * 31.0).sin(),
                    (t * 8.0).min(std::f32::consts::PI).sin() * 0.10,
                ),
                BreakPose::Paper => (
                    (t * 37.0).sin() * 0.035 * (1.0 - t / 1.5),
                    (t * 9.0).sin().abs() * 0.025,
                ),
                BreakPose::Yawn => (0.012 * (t * 1.6).sin(), (t * 1.6).sin().abs() * 0.028),
            };
            if shared && scene.pose == BreakPose::Phone {
                (art.phone_together.clone(), x, y, 1.65)
            } else {
                (art.pose(kind, scene.pose), x, y, 1.0)
            }
        }
    };
    div().w(px(height * ratio)).h(px(height)).relative().child(
        img(image)
            .absolute()
            .left(px(dx * height))
            .bottom(px(dy * height))
            .size_full()
            .object_fit(ObjectFit::Contain),
    )
}

#[derive(Clone, Copy)]
struct HidingSpot {
    host: Option<DockedWindowTarget>,
    fraction: f32,
    x: f32,
    edge_y: f32,
    dpi: f32,
}

impl HidingSpot {
    fn new(host: Option<DockedWindowTarget>, fraction: f32) -> Self {
        if let Some(target) = host {
            let dpi = target.dpi_scale.max(0.5);
            Self {
                host,
                fraction,
                x: (target.rect.left as f32 + target.rect.width() as f32 * fraction) / dpi,
                edge_y: target.rect.top as f32 / dpi,
                dpi,
            }
        } else {
            let (work, dpi) = platform::primary_work_area_logical();
            Self {
                host,
                fraction,
                x: work.left + work.width * fraction,
                edge_y: work.bottom(),
                dpi,
            }
        }
    }

    fn follow(&mut self, headroom: f32) -> bool {
        let Some(mut target) = self.host else {
            return true;
        };
        let DockedWindowStatus::Visible {
            rect,
            work_area,
            dpi_scale,
        } = platform::poll_docked_window(target, (self.x * self.dpi).round() as i32)
        else {
            return false;
        };
        target.rect = rect;
        target.work_area = work_area;
        target.dpi_scale = dpi_scale;
        *self = Self::new(Some(target), self.fraction);
        self.edge_y >= work_area.top + headroom
            && self.edge_y <= work_area.bottom()
            && self.x - headroom * 0.54 >= work_area.left
            && self.x + headroom * 0.54 <= work_area.right()
            && rect.width() as f32 >= dpi_scale * headroom * 2.5
    }
}

pub fn toggle_hide(cx: &mut App) {
    if cx.global::<AppState>().play.hiding() {
        cancel_hide(cx);
    } else {
        start_hide(cx, true);
    }
}

fn start_hide(cx: &mut App, manual: bool) {
    let app = cx.global::<AppState>();
    let prefs = &app.save.preferences;
    if app.play.hiding() || !prefs.display_mode.shows(BearKind::Yier) || prefs.click_through {
        return;
    }
    if app.duo_overlay.is_some() {
        state::finish_duo_scene(cx);
    }
    let app = cx.global::<AppState>();
    let scale = app.save.preferences.scale;
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let fraction = [0.23, 0.38, 0.62, 0.77][(seed / 1000 % 4) as usize];
    let host = platform::find_hiding_window(fraction, 100.0 * scale);
    // 自动玩法只在有适合的窗口时出现，手动开局可借任务栏藏身。
    if host.is_none() && !manual {
        return;
    }
    let spot = HidingSpot::new(host, fraction);
    let art = app.sprites.play.peek.clone();
    let width = 108.0 * scale;
    let height = HIDDEN_HEIGHT;
    let x = spot.x - width * 0.5;
    let y = spot.edge_y - height;
    let bounds = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        #[cfg(target_os = "windows")]
        windows_window_background: WindowsWindowBackground::Transparent,
        ..Default::default()
    };
    let started = Instant::now();
    let handle = cx.open_window(options, move |window, cx| {
        let native = platform::extract_native_handle(window);
        if let Some(hwnd) = native {
            platform::configure_overlay_window(hwnd);
            platform::move_window_logical(hwnd, x, y, spot.dpi, true);
        }
        cx.new(|cx| PeekView::new(native, spot, scale, art, started, cx))
    });
    let Ok(window) = handle else { return };
    let app = cx.global_mut::<AppState>();
    app.play.breaks.dismiss();
    app.play.round = Some(Round {
        window,
        started,
        center_px: spot.x * spot.dpi,
        mischief: (seed / 4000).is_multiple_of(4),
        found: false,
    });
    if let Some(native) = app
        .overlays
        .get(&BearKind::Yier)
        .and_then(|s| s.native_handle)
    {
        platform::set_window_visible(native, false);
    }
    state::refresh_companion_and_tray(cx);
}

pub fn cancel_hide(cx: &mut App) {
    let app = cx.global_mut::<AppState>();
    let Some(round) = app.play.round.take() else {
        return;
    };
    app.play.next_hide = Instant::now() + NEXT_ROUND;
    app.last_tietie_epoch_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    if app.duo_typing.is_none()
        && app.duo_overlay.is_none()
        && let Some(native) = app
            .overlays
            .get(&BearKind::Yier)
            .and_then(|s| s.native_handle)
    {
        platform::set_window_visible(native, true);
    }
    let _ = round
        .window
        .update(cx, |_, window, _| window.remove_window());
    state::refresh_companion_and_tray(cx);
}

struct PeekView {
    native: Option<NativeWindowHandle>,
    spot: HidingSpot,
    scale: f32,
    art: Arc<RenderImage>,
    started: Instant,
    found_at: Option<Instant>,
}

impl PeekView {
    fn new(
        native: Option<NativeWindowHandle>,
        spot: HidingSpot,
        scale: f32,
        art: Arc<RenderImage>,
        started: Instant,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            let mut interval = Duration::from_millis(50);
            loop {
                cx.background_executor().timer(interval).await;
                let Ok(revealed) = this.update(cx, |view, cx| view.tick(cx)) else {
                    break;
                };
                if revealed {
                    interval = Duration::from_millis(16);
                }
            }
        })
        .detach();
        Self {
            native,
            spot,
            scale,
            art,
            started,
            found_at: None,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let previous = self.spot;
        let done = match self.found_at {
            Some(at) => at.elapsed() >= Duration::from_millis(1650),
            None => self.started.elapsed() >= ROUND_TIME,
        };
        if done || !self.spot.follow(100.0 * self.scale) {
            let started = self.started;
            cx.defer(move |cx| {
                if cx
                    .global::<AppState>()
                    .play
                    .round
                    .as_ref()
                    .is_some_and(|r| r.started == started)
                {
                    cancel_hide(cx);
                }
            });
            return false;
        }
        if previous.x != self.spot.x
            || previous.edge_y != self.spot.edge_y
            || previous.dpi != self.spot.dpi
        {
            if let Some(round) = &mut cx.global_mut::<AppState>().play.round {
                round.center_px = self.spot.x * self.spot.dpi;
            }
            if let Some(native) = self.native {
                let h = if self.found_at.is_some() {
                    100.0 * self.scale
                } else {
                    HIDDEN_HEIGHT
                };
                platform::move_window_logical(
                    native,
                    self.spot.x - 54.0 * self.scale,
                    self.spot.edge_y - h,
                    self.spot.dpi,
                    false,
                );
            }
        }
        cx.notify();
        self.found_at.is_some()
    }

    fn found(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.found_at.is_some() {
            return;
        }
        self.found_at = Some(Instant::now());
        let width = 108.0 * self.scale;
        let height = 100.0 * self.scale;
        window.resize(size(px(width), px(height)));
        if let Some(native) = self.native {
            platform::move_and_resize_window_logical(
                native,
                self.spot.x - width * 0.5,
                self.spot.edge_y - height,
                width,
                height,
                self.spot.dpi,
                true,
            );
        }
        if let Some(round) = &mut cx.global_mut::<AppState>().play.round {
            round.found = true;
        }
        cx.defer(state::record_pat);
        cx.notify();
    }
}

impl Render for PeekView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.defer(cancel_hide));
        if let Some(at) = self.found_at {
            let progress = (at.elapsed().as_secs_f32() / 0.30).min(1.0);
            let top = 4.0 + 78.0 * (1.0 - progress).powi(3);
            return root.child(
                img(self.art.clone())
                    .absolute()
                    .top(px(top * self.scale))
                    .w(px(108.0 * self.scale))
                    .h(px(96.0 * self.scale))
                    .object_fit(ObjectFit::Contain),
            );
        }
        // 两只耳尖交替上下探动，中心与探头原画上的耳朵对齐。
        root.children([(12.0, 0.0), (68.0, 1.6)].map(|(x, phase)| {
            let wiggle = (self.started.elapsed().as_secs_f32() * 4.0 + phase).sin() * 2.0;
            div()
                .absolute()
                .left(px(x * self.scale))
                .bottom(px((-12.0 + wiggle) * self.scale))
                .size(px(28.0 * self.scale))
                .rounded_full()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(Self::found))
                .bg(gpui::rgb(0x523025))
        }))
    }
}
