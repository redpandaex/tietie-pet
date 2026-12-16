//! 平台底层适配抽象层：保持核心逻辑与具体操作系统解耦。

use tietie_core::WorkArea;

#[cfg(target_os = "windows")]
mod music_env;
#[cfg(target_os = "windows")]
mod raw_keyboard;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_files;
#[cfg(target_os = "windows")]
mod windows_tray;

#[cfg(target_os = "windows")]
pub use music_env::MusicEnvMonitor;
#[cfg(target_os = "windows")]
pub use raw_keyboard::RawKeyboardMonitor;
#[cfg(target_os = "windows")]
pub use windows::{find_hiding_window, idle_duration, local_hour};
#[cfg(target_os = "windows")]
pub use windows_files::{
    copy_paths_to_clipboard, is_shift_key_down, reveal_in_explorer, send_paths_to_recycle_bin,
    start_outbound_file_drag,
};
#[cfg(target_os = "windows")]
pub use windows_tray::NativeTray;

#[cfg(not(target_os = "windows"))]
#[derive(Clone)]
pub struct MusicEnvMonitor;

#[cfg(not(target_os = "windows"))]
impl MusicEnvMonitor {
    pub fn start(_music_enabled: bool, _env_enabled: bool) -> Self {
        Self
    }

    pub fn set_music_enabled(&self, _enabled: bool) {}

    pub fn set_env_enabled(&self, _enabled: bool) {}

    pub fn music_snapshot(&self) -> tietie_core::MusicBeatSnapshot {
        tietie_core::MusicBeatSnapshot::default()
    }

    pub fn env_snapshot(&self) -> tietie_core::DesktopEnvSnapshot {
        tietie_core::DesktopEnvSnapshot::default()
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_shift_key_down() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn send_paths_to_recycle_bin(_paths: &[std::path::PathBuf]) -> anyhow::Result<usize> {
    Ok(0)
}

#[cfg(not(target_os = "windows"))]
pub fn copy_paths_to_clipboard(_paths: &[std::path::PathBuf]) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn reveal_in_explorer(_path: &std::path::Path) {}

#[cfg(not(target_os = "windows"))]
pub fn start_outbound_file_drag(_paths: &[std::path::PathBuf]) -> anyhow::Result<bool> {
    Ok(false)
}

#[cfg(not(target_os = "windows"))]
#[derive(Clone)]
pub struct NativeTray;

#[cfg(not(target_os = "windows"))]
impl NativeTray {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        _icon_rgba: Vec<u8>,
        _icon_width: u32,
        _icon_height: u32,
        _tooltip: impl Into<String>,
        _activate_action: impl gpui_kit::Action,
        _menu_builder: impl Fn(&mut gpui_kit::App) -> Vec<gpui_kit::MenuItem> + 'static,
        _on_unlock: impl Fn(&mut gpui_kit::App) + 'static,
        _cx: &mut gpui_kit::App,
    ) -> anyhow::Result<Self> {
        Ok(Self)
    }

    pub fn refresh_menu(&self, _cx: &mut gpui_kit::App) -> anyhow::Result<()> {
        Ok(())
    }

    pub fn close(&self, _cx: &mut gpui_kit::App) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
pub fn idle_duration() -> Option<std::time::Duration> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn local_hour() -> u16 {
    12
}

#[cfg(not(target_os = "windows"))]
pub fn find_hiding_window(
    _fraction: f32,
    _headroom: f32,
    _seed: u32,
    _avoid_hwnd: Option<NativeWindowHandle>,
) -> Option<DockedWindowTarget> {
    None
}
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(not(target_os = "windows"))]
#[derive(Clone)]
pub struct RawKeyboardMonitor;

#[cfg(not(target_os = "windows"))]
impl RawKeyboardMonitor {
    pub fn start() -> Self {
        Self
    }

    pub fn set_enabled(&self, _enabled: bool) {}

    pub fn set_sweat_threshold_secs(&self, _secs: u32) {}

    pub fn snapshot(&self, _facing: tietie_core::KeyboardFacing) -> tietie_core::TypingSnapshot {
        tietie_core::TypingSnapshot::default()
    }
}

/// 跨平台不透明原生窗口句柄封装（Windows 上即 `HWND` 指针值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeWindowHandle(pub isize);

/// 物理像素坐标（用于与系统光标位置精确换算）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalPoint {
    pub x: i32,
    pub y: i32,
}

/// 虚拟桌面物理像素矩形（保留多屏负坐标，用于 Win11 DWM 窗口顶边吸附与跟随）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PhysicalRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// 桌宠吸附挂载的目标宿主窗口快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockedWindowTarget {
    pub hwnd: NativeWindowHandle,
    pub pid: u32,
    pub rect: PhysicalRect,
    pub work_area: WorkArea,
    pub dpi_scale: f32,
}

/// 轮询已挂载宿主窗口的状态结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DockedWindowStatus {
    /// 宿主可见、顶边未被遮挡且未处于全屏覆盖，可正常跟随停靠。
    Visible {
        rect: PhysicalRect,
        work_area: WorkArea,
        dpi_scale: f32,
    },
    /// 宿主被其他窗口遮挡、切虚拟桌面（cloaked）或同屏有全屏应用，应暂隐等待恢复。
    Occluded,
    /// 宿主已关闭、最小化、句柄失效或顶边贴屏顶放不下桌宠，应脱附。
    Detached,
}

#[cfg(target_os = "windows")]
pub fn extract_native_handle(window: &gpui_kit::Window) -> Option<NativeWindowHandle> {
    imp::extract_native_handle(window)
}

#[cfg(not(target_os = "windows"))]
pub fn extract_native_handle(_window: &gpui_kit::Window) -> Option<NativeWindowHandle> {
    None
}

/// 优先请求正常的前台切换，减少异常窗口激活闪烁。
pub fn activate_control_window(window: &mut gpui_kit::Window) {
    #[cfg(target_os = "windows")]
    if let Some(handle) = extract_native_handle(window)
        && imp::try_activate_control_window(handle)
    {
        return;
    }
    window.activate_window();
}

#[cfg(target_os = "windows")]
pub fn configure_overlay_window(handle: NativeWindowHandle) {
    imp::configure_overlay_window(handle);
}

#[cfg(not(target_os = "windows"))]
pub fn configure_overlay_window(_handle: NativeWindowHandle) {}

#[cfg(target_os = "windows")]
pub fn configure_quick_menu_window(handle: NativeWindowHandle) {
    imp::configure_quick_menu_window(handle);
}

#[cfg(not(target_os = "windows"))]
pub fn configure_quick_menu_window(_handle: NativeWindowHandle) {}

#[cfg(target_os = "windows")]
pub fn configure_companion_window(
    handle: NativeWindowHandle,
    load_icon_rgba: impl FnOnce() -> Vec<u8>,
    icon_width: u32,
    icon_height: u32,
) {
    imp::configure_companion_window(handle, load_icon_rgba, icon_width, icon_height);
}

#[cfg(not(target_os = "windows"))]
pub fn configure_companion_window(
    _handle: NativeWindowHandle,
    _load_icon_rgba: impl FnOnce() -> Vec<u8>,
    _icon_width: u32,
    _icon_height: u32,
) {
}

#[cfg(target_os = "windows")]
pub fn set_window_visible(handle: NativeWindowHandle, visible: bool) {
    imp::set_window_visible(handle, visible);
}

#[cfg(not(target_os = "windows"))]
pub fn set_window_visible(_handle: NativeWindowHandle, _visible: bool) {}

#[cfg(target_os = "windows")]
pub fn set_click_through(handle: NativeWindowHandle, enabled: bool) {
    imp::set_click_through(handle, enabled);
}

#[cfg(not(target_os = "windows"))]
pub fn set_click_through(_handle: NativeWindowHandle, _enabled: bool) {}

#[cfg(target_os = "windows")]
pub fn move_window_logical(
    handle: NativeWindowHandle,
    logical_x: f32,
    logical_y: f32,
    scale_factor: f32,
    reinforce_topmost: bool,
) {
    imp::move_window_logical(handle, logical_x, logical_y, scale_factor, reinforce_topmost);
}

#[cfg(not(target_os = "windows"))]
pub fn move_window_logical(
    _handle: NativeWindowHandle,
    _logical_x: f32,
    _logical_y: f32,
    _scale_factor: f32,
    _reinforce_topmost: bool,
) {
}

#[cfg(target_os = "windows")]
pub fn move_and_resize_window_logical(
    handle: NativeWindowHandle,
    logical_x: f32,
    logical_y: f32,
    logical_w: f32,
    logical_h: f32,
    scale_factor: f32,
    reinforce_topmost: bool,
) {
    imp::move_and_resize_window_logical(
        handle,
        logical_x,
        logical_y,
        logical_w,
        logical_h,
        scale_factor,
        reinforce_topmost,
    );
}

#[cfg(not(target_os = "windows"))]
pub fn move_and_resize_window_logical(
    _handle: NativeWindowHandle,
    _logical_x: f32,
    _logical_y: f32,
    _logical_w: f32,
    _logical_h: f32,
    _scale_factor: f32,
    _reinforce_topmost: bool,
) {
}

#[cfg(target_os = "windows")]
pub fn primary_work_area_logical() -> (WorkArea, f32) {
    imp::primary_work_area_logical()
}

#[cfg(not(target_os = "windows"))]
pub fn primary_work_area_logical() -> (WorkArea, f32) {
    (WorkArea::default(), 1.0)
}

#[cfg(target_os = "windows")]
pub fn work_area_for_window(handle: NativeWindowHandle) -> (WorkArea, f32) {
    imp::work_area_for_window(handle)
}

#[cfg(not(target_os = "windows"))]
pub fn work_area_for_window(_handle: NativeWindowHandle) -> (WorkArea, f32) {
    (WorkArea::default(), 1.0)
}

#[cfg(target_os = "windows")]
pub fn work_area_for_point_physical(pt: PhysicalPoint) -> (WorkArea, f32) {
    imp::work_area_for_point_physical(pt)
}

#[cfg(not(target_os = "windows"))]
pub fn work_area_for_point_physical(_pt: PhysicalPoint) -> (WorkArea, f32) {
    (WorkArea::default(), 1.0)
}

#[cfg(target_os = "windows")]
pub fn cursor_pos_physical() -> Option<PhysicalPoint> {
    imp::cursor_pos_physical()
}

#[cfg(not(target_os = "windows"))]
pub fn cursor_pos_physical() -> Option<PhysicalPoint> {
    None
}

#[cfg(target_os = "windows")]
pub fn is_left_mouse_down() -> bool {
    imp::is_left_mouse_down()
}

#[cfg(not(target_os = "windows"))]
pub fn is_left_mouse_down() -> bool {
    false
}

/// 在拖动松手时搜索可吸附的可见顶层窗口顶边（支持脚底或光标落于顶边/标题栏区域，自动过滤隐形辅助窗与被遮挡窗口）。
#[cfg(target_os = "windows")]
pub fn find_dock_target_physical(
    foot_x_phys: i32,
    foot_y_phys: i32,
    cursor_x_phys: i32,
    cursor_y_phys: i32,
    snap_above_logical: f32,
    snap_below_logical: f32,
) -> Option<DockedWindowTarget> {
    imp::find_dock_target_physical(
        foot_x_phys,
        foot_y_phys,
        cursor_x_phys,
        cursor_y_phys,
        snap_above_logical,
        snap_below_logical,
    )
}

#[cfg(not(target_os = "windows"))]
pub fn find_dock_target_physical(
    _foot_x_phys: i32,
    _foot_y_phys: i32,
    _cursor_x_phys: i32,
    _cursor_y_phys: i32,
    _snap_above_logical: f32,
    _snap_below_logical: f32,
) -> Option<DockedWindowTarget> {
    None
}

/// 轮询已挂载宿主窗口的最新几何位置、Z 序遮挡与全屏状态。
#[cfg(target_os = "windows")]
pub fn poll_docked_window(
    target: DockedWindowTarget,
    sample_x_phys: i32,
) -> DockedWindowStatus {
    imp::poll_docked_window(target, sample_x_phys)
}

#[cfg(not(target_os = "windows"))]
pub fn poll_docked_window(
    _target: DockedWindowTarget,
    _sample_x_phys: i32,
) -> DockedWindowStatus {
    DockedWindowStatus::Detached
}
