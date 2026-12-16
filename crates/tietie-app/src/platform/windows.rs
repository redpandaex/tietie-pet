//! Windows 11 Win32 底层窗口适配：
//! - 去除 Win11 DWM 圆角裁剪、1px 边框与非客户区阴影；
//! - 支持一键切换 `WS_EX_TRANSPARENT | WS_EX_LAYERED` 防打扰鼠标穿透；
//! - 任务栏感知的工作区读取（`GetMonitorInfoW::rcWork`）与高 DPI 换算；
//! - 无焦点抢占的平滑窗口移动（`SetWindowPos` + `SWP_NOACTIVATE`）。

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, transmute};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tietie_core::WorkArea;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWA_BORDER_COLOR, DWMWA_CLOAKED,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateIcon, DestroyIcon, EnumWindows, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE,
    GWLP_WNDPROC, GetClassNameW, GetCursorPos, GetForegroundWindow, GetLayeredWindowAttributes,
    GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOPMOST, ICON_BIG, ICON_SMALL,
    IsIconic, IsWindow, IsWindowVisible, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, MA_NOACTIVATE,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_MOUSEACTIVATE, WM_NCDESTROY, WM_SETICON, WNDPROC, WS_CAPTION, WS_CHILD, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
use windows::core::BOOL;

use super::{
    DockedWindowStatus, DockedWindowTarget, NativeWindowHandle, PhysicalPoint, PhysicalRect,
};

const DWM_COLOR_NONE: u32 = 0xFFFF_FFFE;
/// 伴生面板 Win11 1px 边框色（COLORREF = 0x00BBGGRR，对应暖焦糖描边 `#DDC6B4`）。
const COMPANION_BORDER_COLORREF: u32 = 0x00B4_C6DD;
const USER_DEFAULT_DPI: f32 = 96.0;

fn to_hwnd(handle: NativeWindowHandle) -> HWND {
    HWND(handle.0 as *mut c_void)
}

pub fn try_activate_control_window(handle: NativeWindowHandle) -> bool {
    let hwnd = to_hwnd(handle);
    unsafe {
        // 最小化窗口仍需走框架的还原流程。
        !IsIconic(hwnd).as_bool()
            && (GetForegroundWindow() == hwnd || SetForegroundWindow(hwnd).as_bool())
    }
}

pub fn extract_native_handle(window: &gpui_kit::Window) -> Option<NativeWindowHandle> {
    let raw = HasWindowHandle::window_handle(window).ok()?;
    match raw.as_raw() {
        RawWindowHandle::Win32(win32) => Some(NativeWindowHandle(win32.hwnd.get())),
        _ => None,
    }
}

fn overlay_wndproc_map() -> &'static Mutex<HashMap<isize, isize>> {
    static MAP: OnceLock<Mutex<HashMap<isize, isize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe extern "system" fn non_activating_overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // 桌宠浮窗拦截 WM_MOUSEACTIVATE 返回 MA_NOACTIVATE：左键摸头与拖拽不抢占编辑器/浏览器键盘焦点
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }

    let key = hwnd.0 as isize;
    let orig = if msg == WM_NCDESTROY {
        overlay_wndproc_map()
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&key))
    } else {
        overlay_wndproc_map()
            .lock()
            .ok()
            .and_then(|map| map.get(&key).copied())
    };

    if let Some(orig_ptr) = orig
        && orig_ptr != 0
    {
        if msg == WM_NCDESTROY {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_ptr);
            }
        }
        let orig_proc: WNDPROC = unsafe { transmute(orig_ptr) };
        return unsafe { CallWindowProcW(orig_proc, hwnd, msg, wparam, lparam) };
    }

    LRESULT(0)
}

unsafe fn install_non_activating_subclass(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let Ok(mut map) = overlay_wndproc_map().lock() else {
        return;
    };
    if map.contains_key(&key) {
        return;
    }
    let hook_ptr = non_activating_overlay_wndproc as *const () as isize;
    let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hook_ptr) };
    if prev != 0 && prev != hook_ptr {
        map.insert(key, prev);
    }
}

/// 强化 Win11 桌宠浮窗样式：隐藏任务栏图标、强制置顶、不抢占焦点、关闭 DWM 边框/圆角阴影。
pub fn configure_overlay_window(handle: NativeWindowHandle) {
    let hwnd = to_hwnd(handle);
    unsafe {
        // 1. 确保包含 WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired =
            ex_style | (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0) as isize;
        if desired != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
        }

        // 2. 安装无焦点抢占子类，确保点击/拖拽桌宠不会打断当前应用输入
        install_non_activating_subclass(hwnd);

        // 3. 禁用 Win11 默认圆角裁剪与 1px 浅灰边框，避免透明浮窗周围出现框线
        disable_dwm_frame(hwnd);

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// 配置右键快捷微菜单浮窗：无任务栏图标、置顶、无系统边框，但允许正常激活以支持失焦自动关闭。
pub fn configure_quick_menu_window(handle: NativeWindowHandle) {
    let hwnd = to_hwnd(handle);
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired = (ex_style | (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize)
            & !(WS_EX_NOACTIVATE.0 as isize);
        if desired != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
        }

        disable_dwm_frame(hwnd);

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
        );
    }
}

unsafe fn disable_dwm_frame(hwnd: HWND) {
    let corner = DWMWCP_DONOTROUND;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of::<u32>() as u32,
        )
    };

    let border_none = DWM_COLOR_NONE;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const _ as *const c_void,
            size_of::<u32>() as u32,
        )
    };

    let nc_policy = DWMNCRP_DISABLED;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &nc_policy as *const _ as *const c_void,
            size_of::<u32>() as u32,
        )
    };
}

fn cached_companion_hicon(
    load_rgba: impl FnOnce() -> Vec<u8>,
    icon_width: u32,
    icon_height: u32,
) -> Option<isize> {
    static COMPANION_HICON: OnceLock<isize> = OnceLock::new();
    if let Some(&cached) = COMPANION_HICON.get() {
        return (cached != 0).then_some(cached);
    }
    let icon_rgba = load_rgba();
    let expected_len = (icon_width as usize)
        .saturating_mul(icon_height as usize)
        .saturating_mul(4);
    if icon_width == 0 || icon_height == 0 || icon_rgba.len() != expected_len {
        return None;
    }
    let mut xor = Vec::with_capacity(icon_rgba.len());
    for px in icon_rgba.as_chunks::<4>().0 {
        xor.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    let mask_stride = (icon_width.div_ceil(32) as usize).saturating_mul(4);
    let and_mask = vec![0_u8; mask_stride.saturating_mul(icon_height as usize)];
    let hicon = unsafe {
        CreateIcon(
            None,
            icon_width as i32,
            icon_height as i32,
            1,
            32,
            and_mask.as_ptr(),
            xor.as_ptr(),
        )
    }
    .ok()?;
    let raw = hicon.0 as isize;
    if raw == 0 {
        return None;
    }
    if COMPANION_HICON.set(raw).is_err() {
        unsafe {
            let _ = DestroyIcon(hicon);
        }
        return COMPANION_HICON.get().copied().filter(|&v| v != 0);
    }
    Some(raw)
}

/// 美化伴生面板 Win11 原生外壳：启用平滑圆角、将系统 1px 边线染成暖奶油色，
/// 并复用全局缓存的双熊徽章图标写入任务栏 / Alt-Tab（避免重复开关面板泄漏 `HICON`）。
pub fn configure_companion_window(
    handle: NativeWindowHandle,
    load_icon_rgba: impl FnOnce() -> Vec<u8>,
    icon_width: u32,
    icon_height: u32,
) {
    let hwnd = to_hwnd(handle);
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );

        let border = COMPANION_BORDER_COLORREF;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );

        if let Some(hicon_raw) = cached_companion_hicon(load_icon_rgba, icon_width, icon_height) {
            let lparam = LPARAM(hicon_raw);
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(lparam));
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(lparam));
        }
    }
}

/// 在不抢占焦点的前提下显示或隐藏宠物浮窗（用于双熊贴贴合体演出切换）。
pub fn set_window_visible(handle: NativeWindowHandle, visible: bool) {
    let hwnd = to_hwnd(handle);
    unsafe {
        let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// 一键切换「防打扰鼠标穿透模式」（`WS_EX_TRANSPARENT | WS_EX_LAYERED`）。
///
/// 在 Win11 DirectComposition（`WS_EX_NOREDIRECTIONBITMAP`）窗口上，仅设置扩展样式位
/// 而不调用 `SetLayeredWindowAttributes`，即可在保持 60fps 透明 GPU 渲染的同时让所有鼠标点击穿透。
pub fn set_click_through(handle: NativeWindowHandle, enabled: bool) {
    let hwnd = to_hwnd(handle);
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mask = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
        let updated = if enabled {
            ex_style | mask
        } else {
            ex_style & !mask
        };
        if updated != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// 以逻辑坐标平滑移动浮窗（不抢占其他应用焦点）。
pub fn move_window_logical(
    handle: NativeWindowHandle,
    logical_x: f32,
    logical_y: f32,
    scale_factor: f32,
    reinforce_topmost: bool,
) {
    let hwnd = to_hwnd(handle);
    let scale = scale_factor.max(0.5);
    let phys_x = (logical_x * scale).round() as i32;
    let phys_y = (logical_y * scale).round() as i32;

    let (insert_after, flags) = if reinforce_topmost {
        (Some(HWND_TOPMOST), SWP_NOSIZE | SWP_NOACTIVATE)
    } else {
        (None, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER)
    };

    unsafe {
        let _ = SetWindowPos(hwnd, insert_after, phys_x, phys_y, 0, 0, flags);
    }
}

/// 同步调整浮窗逻辑位置与物理像素尺寸（用于实时宠物缩放倍率切换）。
pub fn move_and_resize_window_logical(
    handle: NativeWindowHandle,
    logical_x: f32,
    logical_y: f32,
    logical_w: f32,
    logical_h: f32,
    scale_factor: f32,
    reinforce_topmost: bool,
) {
    let hwnd = to_hwnd(handle);
    let scale = scale_factor.max(0.5);
    let phys_x = (logical_x * scale).round() as i32;
    let phys_y = (logical_y * scale).round() as i32;
    let phys_w = (logical_w * scale).round().max(64.0) as i32;
    let phys_h = (logical_h * scale).round().max(64.0) as i32;

    let (insert_after, flags) = if reinforce_topmost {
        (Some(HWND_TOPMOST), SWP_NOACTIVATE)
    } else {
        (None, SWP_NOACTIVATE | SWP_NOZORDER)
    };

    unsafe {
        let _ = SetWindowPos(hwnd, insert_after, phys_x, phys_y, phys_w, phys_h, flags);
    }
}

/// 读取主显示器扣除任务栏后的逻辑工作区与 DPI 缩放比。
pub fn primary_work_area_logical() -> (WorkArea, f32) {
    unsafe {
        let hmonitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmonitor, &mut info).as_bool() {
            return (WorkArea::default(), 1.0);
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x > 0
        {
            dpi_x as f32 / USER_DEFAULT_DPI
        } else {
            1.0
        };
        (rect_to_work_area(info.rcWork, scale), scale)
    }
}

/// 读取指定窗口所在显示器的工作区与 DPI 缩放比（多显示器拖拽自动适配）。
pub fn work_area_for_window(handle: NativeWindowHandle) -> (WorkArea, f32) {
    let hwnd = to_hwnd(handle);
    unsafe {
        let hmonitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmonitor, &mut info).as_bool() {
            return primary_work_area_logical();
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 {
            dpi as f32 / USER_DEFAULT_DPI
        } else {
            1.0
        };
        (rect_to_work_area(info.rcWork, scale), scale)
    }
}

/// 读取指定物理坐标点所在显示器的逻辑工作区与 DPI 缩放比（多屏右键微菜单定位）。
pub fn work_area_for_point_physical(pt: PhysicalPoint) -> (WorkArea, f32) {
    unsafe {
        let hmonitor = MonitorFromPoint(POINT { x: pt.x, y: pt.y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmonitor, &mut info).as_bool() {
            return primary_work_area_logical();
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x > 0
        {
            dpi_x as f32 / USER_DEFAULT_DPI
        } else {
            1.0
        };
        (rect_to_work_area(info.rcWork, scale), scale)
    }
}

fn rect_to_work_area(rect: windows::Win32::Foundation::RECT, scale: f32) -> WorkArea {
    let s = scale.max(0.5);
    WorkArea {
        left: rect.left as f32 / s,
        top: rect.top as f32 / s,
        width: (rect.right - rect.left) as f32 / s,
        height: (rect.bottom - rect.top) as f32 / s,
    }
}

pub fn cursor_pos_physical() -> Option<PhysicalPoint> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        Some(PhysicalPoint { x: pt.x, y: pt.y })
    }
}

pub fn is_left_mouse_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
}

pub fn idle_duration() -> Option<Duration> {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetLastInputInfo(&mut last)
            .as_bool()
            .then(|| Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime) as u64))
    }
}

pub fn local_hour() -> u16 {
    unsafe { GetLocalTime().wHour }
}

const MIN_DOCK_HOST_WIDTH_PX: i32 = 120;
const MIN_DOCK_HOST_HEIGHT_PX: i32 = 60;

fn dwm_extended_frame_bounds(hwnd: HWND) -> Option<PhysicalRect> {
    let mut rect = RECT::default();
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .is_ok()
    };
    if !ok || rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    Some(PhysicalRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok()
    };
    ok && cloaked != 0
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

fn is_ignored_shell_or_popup_class(hwnd: HWND) -> bool {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        class_name.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Xaml_WindowedPopupClass"
            | "PopupHost"
            | "#32768"
            | "tooltips_class32"
    )
}

fn rect_contains_point(rect: PhysicalRect, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

fn monitor_metrics_for_point(pt: POINT) -> Option<(RECT, RECT, WorkArea, f32)> {
    unsafe {
        let hmonitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmonitor, &mut info).as_bool() {
            return None;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x > 0
        {
            dpi_x as f32 / USER_DEFAULT_DPI
        } else {
            1.0
        };
        let work = rect_to_work_area(info.rcWork, scale);
        Some((info.rcMonitor, info.rcWork, work, scale))
    }
}

fn is_monitor_covered_by_fullscreen_foreground(
    rc_monitor: RECT,
    host_hwnd: HWND,
    self_pid: u32,
) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null()
            || fg == host_hwnd
            || !IsWindowVisible(fg).as_bool()
            || IsIconic(fg).as_bool()
            || is_window_cloaked(fg)
        {
            return false;
        }
        if window_pid(fg) == self_pid || is_ignored_shell_or_popup_class(fg) {
            return false;
        }
        // 带标准标题栏（WS_CAPTION）的最大化窗口（如自动隐藏任务栏时的 Chrome/VS Code）不视为独占全屏
        let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
        if (style & WS_CAPTION.0) == WS_CAPTION.0 {
            return false;
        }
        let Some(fg_rect) = dwm_extended_frame_bounds(fg) else {
            return false;
        };
        fg_rect.left <= rc_monitor.left + 2
            && fg_rect.top <= rc_monitor.top + 2
            && fg_rect.right >= rc_monitor.right - 2
            && fg_rect.bottom >= rc_monitor.bottom - 2
    }
}

/// 仅将真正不透明的普通顶层应用窗口视作可挂载候选与遮挡体，
/// 彻底过滤 Win11 常见的隐形 ToolWindow / NoActivate / 透明 Layered / Shell 覆盖层。
unsafe fn is_real_opaque_app_window(hwnd: HWND, self_pid: u32, rect: PhysicalRect) -> bool {
    if window_pid(hwnd) == self_pid || is_ignored_shell_or_popup_class(hwnd) {
        return false;
    }
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    if (style & WS_CHILD.0) != 0 {
        return false;
    }
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0)) != 0 {
        return false;
    }
    if rect.width() < MIN_DOCK_HOST_WIDTH_PX || rect.height() < MIN_DOCK_HOST_HEIGHT_PX {
        return false;
    }
    if (ex_style & WS_EX_LAYERED.0) != 0 {
        let mut alpha = 255u8;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        if unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)) }
            .is_ok()
            && (flags.0 & LWA_ALPHA.0) != 0
            && alpha < 200
        {
            return false;
        }
    }
    true
}

/// 某顶层窗口在 Z 序上是否可以遮挡其下方窗口的顶边。
fn visible_occluder_rect(hwnd: HWND, self_pid: u32) -> Option<PhysicalRect> {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || is_window_cloaked(hwnd)
        {
            return None;
        }
        let rect = dwm_extended_frame_bounds(hwnd)?;
        if !is_real_opaque_app_window(hwnd, self_pid, rect) {
            return None;
        }
        Some(rect)
    }
}

struct HideSearch {
    fraction: f32,
    headroom: f32,
    candidates: Vec<DockedWindowTarget>,
}

/// 与普通停靠共用宿主过滤和遮挡检查，收集所有可容纳探头动画的可见顶边，
/// 并按种子随机挑选（有多个候选时尽量避开上一局藏过的窗口）。
pub fn find_hiding_window(
    fraction: f32,
    headroom: f32,
    seed: u32,
    avoid_hwnd: Option<NativeWindowHandle>,
) -> Option<DockedWindowTarget> {
    let mut search = HideSearch {
        fraction,
        headroom,
        candidates: Vec::with_capacity(8),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_hiding_windows),
            LPARAM(&mut search as *mut HideSearch as isize),
        );
    }
    if search.candidates.is_empty() {
        return None;
    }
    if search.candidates.len() > 1
        && let Some(prev) = avoid_hwnd
    {
        search.candidates.retain(|c| c.hwnd != prev);
    }
    let idx = (seed as usize) % search.candidates.len();
    Some(search.candidates[idx])
}

unsafe extern "system" fn enum_hiding_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = unsafe { &mut *(lparam.0 as *mut HideSearch) };
    if search.candidates.len() >= 12 {
        return BOOL(0);
    }
    let Some(rect) = visible_occluder_rect(hwnd, std::process::id()) else {
        return BOOL(1);
    };
    let x = rect.left + (rect.width() as f32 * search.fraction).round() as i32;
    let Some((_, _, work_area, dpi_scale)) = monitor_metrics_for_point(POINT { x, y: rect.top }) else {
        return BOOL(1);
    };
    if rect.top as f32 / dpi_scale < work_area.top + search.headroom
        || rect.width() as f32 / dpi_scale < search.headroom * 2.5
        || x as f32 / dpi_scale - search.headroom * 0.54 < work_area.left
        || x as f32 / dpi_scale + search.headroom * 0.54 > work_area.right()
        || rect.top as f32 / dpi_scale > work_area.bottom()
    {
        return BOOL(1);
    }
    let target = DockedWindowTarget {
        hwnd: NativeWindowHandle(hwnd.0 as isize),
        pid: window_pid(hwnd),
        rect,
        work_area,
        dpi_scale,
    };
    if matches!(poll_docked_window(target, x), DockedWindowStatus::Visible { .. }) {
        search.candidates.push(target);
    }
    BOOL(1)
}

struct DockSearchContext {
    self_pid: u32,
    foot_x: i32,
    foot_y: i32,
    cursor_x: i32,
    cursor_y: i32,
    snap_above_logical: f32,
    snap_below_logical: f32,
    occluders: Vec<PhysicalRect>,
    found: Option<DockedWindowTarget>,
}

unsafe extern "system" fn enum_dock_candidates(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut DockSearchContext) };
    if ctx.found.is_some() {
        return BOOL(0);
    }

    let pid = window_pid(hwnd);
    if pid == 0 || pid == ctx.self_pid {
        return BOOL(1);
    }

    unsafe {
        if !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || is_window_cloaked(hwnd)
        {
            return BOOL(1);
        }

        let Some(rect) = dwm_extended_frame_bounds(hwnd) else {
            return BOOL(1);
        };

        if !is_real_opaque_app_window(hwnd, ctx.self_pid, rect) {
            return BOOL(1);
        }

        let sample_x = ctx.cursor_x.clamp(rect.left + 8, rect.right - 8);
        if let Some((_rc_mon, _rc_work, work_area, dpi_scale)) =
            monitor_metrics_for_point(POINT { x: sample_x, y: rect.top })
        {
            let snap_above = (ctx.snap_above_logical * dpi_scale).round() as i32;
            let snap_below = (ctx.snap_below_logical * dpi_scale).round() as i32;
            let cursor_above = (32.0 * dpi_scale).round() as i32;
            let cursor_below = (56.0 * dpi_scale).round() as i32;
            let edge_slack = (10.0 * dpi_scale).round() as i32;

            // 两种自然拖放姿势均可触发挂载：
            // 1) 把小熊脚底/键盘底缘直接放到窗口顶边附近；
            // 2) 拎着小熊把鼠标光标放到目标窗口顶边/标题栏带状区松手。
            let foot_hit = ctx.foot_x >= rect.left - edge_slack
                && ctx.foot_x <= rect.right + edge_slack
                && ctx.foot_y >= rect.top - snap_above
                && ctx.foot_y <= rect.top + snap_below;

            let cursor_hit = ctx.cursor_x >= rect.left
                && ctx.cursor_x <= rect.right
                && ctx.cursor_y >= rect.top - cursor_above
                && ctx.cursor_y <= rect.top + cursor_below;

            if foot_hit || cursor_hit {
                let probe_x = if cursor_hit {
                    ctx.cursor_x.clamp(rect.left + 8, rect.right - 8)
                } else {
                    ctx.foot_x.clamp(rect.left + 8, rect.right - 8)
                };
                let probe_y = (rect.top + (10.0 * dpi_scale).round() as i32).min(rect.bottom - 1);
                let occluded = ctx
                    .occluders
                    .iter()
                    .any(|occ| rect_contains_point(*occ, probe_x, probe_y));
                if !occluded {
                    ctx.found = Some(DockedWindowTarget {
                        hwnd: NativeWindowHandle(hwnd.0 as isize),
                        pid,
                        rect,
                        work_area,
                        dpi_scale,
                    });
                    return BOOL(0);
                }
            }
        }

        ctx.occluders.push(rect);
    }

    BOOL(1)
}

pub fn find_dock_target_physical(
    foot_x_phys: i32,
    foot_y_phys: i32,
    cursor_x_phys: i32,
    cursor_y_phys: i32,
    snap_above_logical: f32,
    snap_below_logical: f32,
) -> Option<DockedWindowTarget> {
    let mut ctx = DockSearchContext {
        self_pid: std::process::id(),
        foot_x: foot_x_phys,
        foot_y: foot_y_phys,
        cursor_x: cursor_x_phys,
        cursor_y: cursor_y_phys,
        snap_above_logical,
        snap_below_logical,
        occluders: Vec::with_capacity(24),
        found: None,
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_dock_candidates),
            LPARAM(&mut ctx as *mut DockSearchContext as isize),
        );
    }

    ctx.found
}

pub fn poll_docked_window(
    target: DockedWindowTarget,
    sample_x_phys: i32,
) -> DockedWindowStatus {
    let hwnd = to_hwnd(target.hwnd);
    let self_pid = std::process::id();

    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || window_pid(hwnd) != target.pid
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            return DockedWindowStatus::Detached;
        }

        if is_window_cloaked(hwnd) {
            return DockedWindowStatus::Occluded;
        }

        let Some(rect) = dwm_extended_frame_bounds(hwnd) else {
            return DockedWindowStatus::Detached;
        };
        if rect.width() < MIN_DOCK_HOST_WIDTH_PX || rect.height() < MIN_DOCK_HOST_HEIGHT_PX {
            return DockedWindowStatus::Detached;
        }

        let clamped_x = sample_x_phys.clamp(rect.left + 8, rect.right - 8);
        let Some((rc_mon, _rc_work, work_area, dpi_scale)) =
            monitor_metrics_for_point(POINT { x: clamped_x, y: rect.top })
        else {
            return DockedWindowStatus::Detached;
        };

        // 同屏被其他独占全屏应用（游戏 / 浏览器 F11 / 全屏视频）覆盖时暂隐，退出后恢复
        if is_monitor_covered_by_fullscreen_foreground(rc_mon, hwnd, self_pid) {
            return DockedWindowStatus::Occluded;
        }

        // 仅沿 GW_HWNDPREV 向上检查 Z 序高于宿主的真实应用窗口，判断顶边落脚点是否被遮挡
        let probe_y = (rect.top + (10.0 * dpi_scale).round() as i32).min(rect.bottom - 1);
        let mut upper = GetWindow(hwnd, GW_HWNDPREV).ok();
        let mut guard = 0usize;
        while let Some(u) = upper
            && !u.0.is_null()
            && guard < 128
        {
            guard += 1;
            if let Some(occ_rect) = visible_occluder_rect(u, self_pid)
                && rect_contains_point(occ_rect, clamped_x, probe_y)
            {
                return DockedWindowStatus::Occluded;
            }
            upper = GetWindow(u, GW_HWNDPREV).ok();
        }

        DockedWindowStatus::Visible {
            rect,
            work_area,
            dpi_scale,
        }
    }
}
