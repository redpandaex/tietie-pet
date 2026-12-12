//! Windows 11 后台全局键盘监听（基于 Win32 Raw Input + `HWND_MESSAGE` 隐藏消息窗口）。
//!
//! 特点：
//! - 使用 `RIDEV_INPUTSINK` 在独立消息线程中被动接收硬件按键事件，零输入延迟、不阻塞系统打字；
//! - 仅将物理扫描码/虚拟键码映射为 60% 键位枚举 `KeyId` 与时间戳，绝不记录、存储或拼接任何输入文本；
//! - 关闭打字同步模式时通过 `AtomicBool` 门控直接丢弃事件。

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tietie_core::{KeyId, KeyboardFacing, TypingSnapshot, TypingTracker};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_CAPITAL};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    RI_KEY_BREAK, RI_KEY_E0, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_INPUT, WNDCLASSW,
};
use windows::core::PCWSTR;

struct RawTrackerState {
    tracker: TypingTracker,
    /// 记录已按下键对应的规范化虚拟键码与按下时刻，用于在 UIPI/UAC 丢弃抬起事件时自动自愈。
    held_vkeys: HashMap<KeyId, (u16, Instant)>,
}

struct RawInputSink {
    enabled: AtomicBool,
    state: Mutex<RawTrackerState>,
}

static GLOBAL_SINK: OnceLock<Arc<RawInputSink>> = OnceLock::new();

fn sink() -> &'static Arc<RawInputSink> {
    GLOBAL_SINK.get_or_init(|| {
        Arc::new(RawInputSink {
            enabled: AtomicBool::new(false),
            state: Mutex::new(RawTrackerState {
                tracker: TypingTracker::new(),
                held_vkeys: HashMap::new(),
            }),
        })
    })
}

fn normalize_vkey(vkey: u16, make_code: u16, is_e0: bool) -> u16 {
    match vkey {
        0x10 => {
            if make_code == 0x36 {
                0xA1 // VK_RSHIFT
            } else {
                0xA0 // VK_LSHIFT
            }
        }
        0x11 => {
            if is_e0 {
                0xA3 // VK_RCONTROL
            } else {
                0xA2 // VK_LCONTROL
            }
        }
        0x12 => {
            if is_e0 {
                0xA5 // VK_RMENU
            } else {
                0xA4 // VK_LMENU
            }
        }
        other => other,
    }
}

#[derive(Clone)]
pub struct RawKeyboardMonitor {
    sink: Arc<RawInputSink>,
}

impl RawKeyboardMonitor {
    /// 启动后台 `HWND_MESSAGE` Raw Input 监听线程（幂等，全局仅创建一次）。
    pub fn start() -> Self {
        let shared = sink().clone();
        static THREAD_STARTED: AtomicBool = AtomicBool::new(false);
        if !THREAD_STARTED.swap(true, Ordering::SeqCst) {
            let _ = std::thread::Builder::new()
                .name("tietie-raw-input".to_string())
                .spawn(run_raw_input_loop);
        }
        Self { sink: shared }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.sink.enabled.store(enabled, Ordering::Release);
        if !enabled && let Ok(mut state) = self.sink.state.lock() {
            state.tracker.reset();
            state.held_vkeys.clear();
        }
    }

    pub fn set_sweat_threshold_secs(&self, secs: u32) {
        if let Ok(mut state) = self.sink.state.lock() {
            state.tracker.set_sweat_threshold_secs(secs);
        }
    }

    pub fn snapshot(&self, facing: KeyboardFacing) -> TypingSnapshot {
        match self.sink.state.lock() {
            Ok(mut state) => {
                let now = Instant::now();
                // 防止切到管理员窗口/UAC/锁屏时因 UIPI 丢失 KeyUp 导致按键永久卡亮
                if !state.held_vkeys.is_empty() {
                    let stale: Vec<KeyId> = state
                        .held_vkeys
                        .iter()
                        .filter_map(|(&key, &(vk, pressed_at))| {
                            if now.saturating_duration_since(pressed_at)
                                >= Duration::from_millis(220)
                                && unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) == 0 }
                            {
                                Some(key)
                            } else {
                                None
                            }
                        })
                        .collect();
                    for key in stale {
                        state.held_vkeys.remove(&key);
                        state.tracker.record_key_event(key, false, now);
                    }
                }
                let mut snap = state.tracker.snapshot_for(now, facing);
                snap.caps_lock_on = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
                snap
            }
            Err(_) => TypingSnapshot::default(),
        }
    }
}

fn run_raw_input_loop() {
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name: Vec<u16> = "TieTieRawInputWindow\0".encode_utf16().collect();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(raw_input_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        ) else {
            log::warn!("failed to create HWND_MESSAGE for Raw Input");
            return;
        };

        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01, // Generic Desktop Controls
            usUsage: 0x06,     // Keyboard
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        if RegisterRawInputDevices(&[rid], size_of::<RAWINPUTDEVICE>() as u32).is_err() {
            log::warn!("RegisterRawInputDevices failed");
            return;
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn raw_input_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        let shared = sink();
        if shared.enabled.load(Ordering::Acquire) {
            unsafe {
                let mut raw = RAWINPUT::default();
                let mut size = size_of::<RAWINPUT>() as u32;
                let res = GetRawInputData(
                    HRAWINPUT(lparam.0 as *mut c_void),
                    RID_INPUT,
                    Some(&mut raw as *mut _ as *mut c_void),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                );
                if res != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                    let kb = raw.data.keyboard;
                    let flags = kb.Flags as u32;
                    let is_down = (flags & RI_KEY_BREAK) == 0;
                    let is_e0 = (flags & RI_KEY_E0) != 0;
                    if let Some(key) = KeyId::from_win32_raw(kb.VKey, kb.MakeCode, is_e0)
                        && let Ok(mut state) = shared.state.lock()
                    {
                        let now = Instant::now();
                        if is_down {
                            let norm_vk = normalize_vkey(kb.VKey, kb.MakeCode, is_e0);
                            state.held_vkeys.insert(key, (norm_vk, now));
                        } else {
                            state.held_vkeys.remove(&key);
                        }
                        state.tracker.record_key_event(key, is_down, now);
                    }
                }
            }
        }
        // 按 Win32 规范交给 DefWindowProcW 执行 WM_INPUT（含前景 RIM_INPUT）系统清理
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
