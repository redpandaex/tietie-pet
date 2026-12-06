//! Windows 11 Win32 底层窗口适配：
//! - 去除 Win11 DWM 圆角裁剪、1px 边框与非客户区阴影；
//! - 支持一键切换 `WS_EX_TRANSPARENT | WS_EX_LAYERED` 防打扰鼠标穿透；
//! - 任务栏感知的工作区读取（`GetMonitorInfoW::rcWork`）与高 DPI 换算；
//! - 无焦点抢占的平滑窗口移动（`SetWindowPos` + `SWP_NOACTIVATE`）。

use std::ffi::c_void;
use std::mem::size_of;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tietie_core::WorkArea;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWA_BORDER_COLOR,
    DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, GWL_EXSTYLE, GetCursorPos, GetWindowLongPtrW, HWND_TOPMOST, ICON_BIG, ICON_SMALL,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_SETICON,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

use super::{NativeWindowHandle, PhysicalPoint};

const DWM_COLOR_NONE: u32 = 0xFFFF_FFFE;
/// 伴生面板 Win11 1px 边框色（COLORREF = 0x00BBGGRR，对应暖焦糖描边 `#DDC6B4`）。
const COMPANION_BORDER_COLORREF: u32 = 0x00B4_C6DD;
const USER_DEFAULT_DPI: f32 = 96.0;

fn to_hwnd(handle: NativeWindowHandle) -> HWND {
    HWND(handle.0 as *mut c_void)
}

pub fn extract_native_handle(window: &gpui::Window) -> Option<NativeWindowHandle> {
    let raw = HasWindowHandle::window_handle(window).ok()?;
    match raw.as_raw() {
        RawWindowHandle::Win32(win32) => Some(NativeWindowHandle(win32.hwnd.get())),
        _ => None,
    }
}

/// 强化 Win11 桌宠浮窗样式：隐藏任务栏图标、强制置顶、关闭 DWM 边框/圆角阴影。
pub fn configure_overlay_window(handle: NativeWindowHandle) {
    let hwnd = to_hwnd(handle);
    unsafe {
        // 1. 确保包含 WS_EX_TOOLWINDOW | WS_EX_TOPMOST
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired = ex_style | (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize;
        if desired != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
        }

        // 2. 禁用 Win11 默认圆角裁剪与 1px 浅灰边框，避免透明浮窗周围出现框线
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );

        let border_none = DWM_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );

        let nc_policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &nc_policy as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );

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

/// 美化伴生面板 Win11 原生外壳：启用平滑圆角、将系统 1px 边线染成暖奶油色，
/// 并写入任务栏 / Alt-Tab 专属双熊徽章图标（`WM_SETICON`）。
pub fn configure_companion_window(
    handle: NativeWindowHandle,
    icon_rgba: &[u8],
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

        let expected_len = (icon_width as usize)
            .saturating_mul(icon_height as usize)
            .saturating_mul(4);
        if icon_width > 0 && icon_height > 0 && icon_rgba.len() == expected_len {
            let mut xor = Vec::with_capacity(icon_rgba.len());
            for px in icon_rgba.as_chunks::<4>().0 {
                xor.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
            let mask_stride = (icon_width.div_ceil(32) as usize).saturating_mul(4);
            let and_mask = vec![0_u8; mask_stride.saturating_mul(icon_height as usize)];
            if let Ok(hicon) = CreateIcon(
                None,
                icon_width as i32,
                icon_height as i32,
                1,
                32,
                and_mask.as_ptr(),
                xor.as_ptr(),
            ) {
                let lparam = LPARAM(hicon.0 as isize);
                let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(lparam));
                let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(lparam));
            }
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
