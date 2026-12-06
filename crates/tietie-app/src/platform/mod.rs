//! 平台底层适配抽象层：保持核心逻辑与具体操作系统解耦。

use tietie_core::WorkArea;

#[cfg(target_os = "windows")]
mod raw_keyboard;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub use raw_keyboard::RawKeyboardMonitor;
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

    pub fn snapshot(&self) -> tietie_core::TypingSnapshot {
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

#[cfg(target_os = "windows")]
pub fn extract_native_handle(window: &gpui::Window) -> Option<NativeWindowHandle> {
    imp::extract_native_handle(window)
}

#[cfg(not(target_os = "windows"))]
pub fn extract_native_handle(_window: &gpui::Window) -> Option<NativeWindowHandle> {
    None
}

#[cfg(target_os = "windows")]
pub fn configure_overlay_window(handle: NativeWindowHandle) {
    imp::configure_overlay_window(handle);
}

#[cfg(not(target_os = "windows"))]
pub fn configure_overlay_window(_handle: NativeWindowHandle) {}

#[cfg(target_os = "windows")]
pub fn configure_companion_window(
    handle: NativeWindowHandle,
    icon_rgba: &[u8],
    icon_width: u32,
    icon_height: u32,
) {
    imp::configure_companion_window(handle, icon_rgba, icon_width, icon_height);
}

#[cfg(not(target_os = "windows"))]
pub fn configure_companion_window(
    _handle: NativeWindowHandle,
    _icon_rgba: &[u8],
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
