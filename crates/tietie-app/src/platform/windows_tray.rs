//! Windows 11 原生系统托盘实现（直接基于 Win32 `Shell_NotifyIconW` + `gpui_kit::MenuItem`）。
//!
//! 用于与 `gpui-kit 1.0` 无缝对接，避免第三方 `gpui-tray` 锁死在旧版 `gpui` / `gpui-pre` 上，
//! 并内置 `TaskbarCreated` 重注册处理与 `WM_WTSSESSION_CHANGE` 锁屏解锁通知。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem::size_of;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

use anyhow::{Context as _, Result, bail};
use gpui_kit::{Action, App, MenuItem};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, GWLP_USERDATA, GetCursorPos, GetWindowLongPtrW, HICON,
    HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, SetWindowLongPtrW, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CONTEXTMENU,
    WM_LBUTTONUP, WM_NCCREATE, WM_NCDESTROY, WM_NULL, WM_RBUTTONUP, WM_WTSSESSION_CHANGE,
    WNDCLASSW, WTS_SESSION_UNLOCK,
};
use windows::core::{PCWSTR, w};

const CALLBACK_MESSAGE: u32 = WM_APP + 0x471;
const ICON_ID: u32 = 1;

enum TrayEvent {
    Activated,
    MenuCommand { generation: u64, item_id: u32 },
    SessionUnlocked,
}

#[derive(Clone, PartialEq, Eq)]
enum CompiledItem {
    Separator,
    Action {
        id: u32,
        label: String,
        checked: bool,
        enabled: bool,
    },
    Submenu {
        label: String,
        enabled: bool,
        items: Vec<Self>,
    },
}

struct ActionTable {
    generation: u64,
    actions: HashMap<u32, Box<dyn Action>>,
}

struct NativeMenu {
    handle: HMENU,
}

impl NativeMenu {
    fn new() -> Result<Self> {
        let handle = unsafe { CreatePopupMenu() }.context("CreatePopupMenu failed")?;
        Ok(Self { handle })
    }
}

impl Drop for NativeMenu {
    fn drop(&mut self) {
        if let Err(err) = unsafe { DestroyMenu(self.handle) } {
            log::warn!("failed to destroy tray menu: {err}");
        }
    }
}

type CommandMap = HashMap<u32, (u64, u32)>;

struct WindowState {
    hwnd: HWND,
    icon: HICON,
    tooltip: String,
    menu: Option<NativeMenu>,
    command_map: CommandMap,
    events: async_channel::Sender<TrayEvent>,
}

impl WindowState {
    fn add_notify_icon(&self) -> Result<()> {
        let mut data = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).expect("NOTIFYICONDATAW size"),
            hWnd: self.hwnd,
            uID: ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: CALLBACK_MESSAGE,
            hIcon: self.icon,
            ..Default::default()
        };
        copy_utf16(&self.tooltip, &mut data.szTip);
        if unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            Ok(())
        } else {
            bail!("Shell_NotifyIconW(NIM_ADD) failed")
        }
    }

    fn delete_notify_icon(&self) {
        if self.hwnd.is_invalid() {
            return;
        }
        let data = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).expect("NOTIFYICONDATAW size"),
            hWnd: self.hwnd,
            uID: ICON_ID,
            ..Default::default()
        };
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }

    fn show_menu(&self) {
        let Some(menu) = self.menu.as_ref() else {
            return;
        };
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_err() {
                return;
            }
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu.handle,
                TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            )
            .0 as u32;
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            if let Some(&(generation, item_id)) = self.command_map.get(&cmd) {
                let _ = self.events.try_send(TrayEvent::MenuCommand {
                    generation,
                    item_id,
                });
            }
        }
    }

    fn cleanup(&mut self) {
        self.delete_notify_icon();
        self.command_map.clear();
        self.menu = None;
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = WTSUnRegisterSessionNotification(self.hwnd);
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                if let Err(err) = DestroyWindow(self.hwnd) {
                    log::warn!("failed to destroy tray hidden window: {err}");
                }
            }
            self.hwnd = HWND::default();
        }
        if !self.icon.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
            self.icon = HICON::default();
        }
    }
}

impl Drop for WindowState {
    fn drop(&mut self) {
        self.cleanup();
    }
}

type MenuBuilder = dyn Fn(&mut App) -> Vec<MenuItem>;
type UnlockCallback = dyn Fn(&mut App);

struct TrayInner {
    closed: Cell<bool>,
    generation: Cell<u64>,
    compiled_menu: RefCell<Vec<CompiledItem>>,
    actions: RefCell<ActionTable>,
    activate_action: Box<dyn Action>,
    menu_builder: Box<MenuBuilder>,
    on_unlock: Option<Box<UnlockCallback>>,
    window_state: RefCell<Option<Box<WindowState>>>,
}

#[derive(Clone)]
pub struct NativeTray {
    inner: Rc<TrayInner>,
}

impl NativeTray {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        icon_rgba: Vec<u8>,
        icon_width: u32,
        icon_height: u32,
        tooltip: impl Into<String>,
        activate_action: impl Action,
        menu_builder: impl Fn(&mut App) -> Vec<MenuItem> + 'static,
        on_unlock: impl Fn(&mut App) + 'static,
        cx: &mut App,
    ) -> Result<Self> {
        register_window_class()?;
        let icon = create_rgba_icon(&icon_rgba, icon_width, icon_height)?;
        let generation = 1;
        let (compiled, actions) = compile_menu(generation, menu_builder(cx));
        let (native_menu, command_map) = build_native_menu(generation, &compiled)?;
        let (events_tx, events_rx) = async_channel::unbounded();

        let mut state = Box::new(WindowState {
            hwnd: HWND::default(),
            icon,
            tooltip: tooltip.into(),
            menu: Some(native_menu),
            command_map,
            events: events_tx,
        });
        let state_ptr: *mut WindowState = &mut *state;
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("tietie-pet-tray-window-class"),
                w!("tietie-pet-tray"),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module_instance()?),
                Some(state_ptr.cast()),
            )
        }
        .context("CreateWindowExW for tray failed")?;
        state.hwnd = hwnd;
        let _ = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) };
        state.add_notify_icon()?;

        let inner = Rc::new(TrayInner {
            closed: Cell::new(false),
            generation: Cell::new(generation),
            compiled_menu: RefCell::new(compiled),
            actions: RefCell::new(actions),
            activate_action: Box::new(activate_action),
            menu_builder: Box::new(menu_builder),
            on_unlock: Some(Box::new(on_unlock)),
            window_state: RefCell::new(Some(state)),
        });

        spawn_event_receiver(cx, Rc::downgrade(&inner), events_rx);
        Ok(Self { inner })
    }

    pub fn refresh_menu(&self, cx: &mut App) -> Result<()> {
        self.inner.refresh_menu(cx)
    }

    pub fn close(&self, _cx: &mut App) -> Result<()> {
        self.inner.close();
        Ok(())
    }
}

fn spawn_event_receiver(
    cx: &App,
    inner: Weak<TrayInner>,
    events: async_channel::Receiver<TrayEvent>,
) {
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            let Some(inner) = inner.upgrade() else {
                break;
            };
            cx.update(|cx| inner.handle_event(event, cx));
        }
    })
    .detach();
}

impl TrayInner {
    fn refresh_menu(&self, cx: &mut App) -> Result<()> {
        if self.closed.get() {
            return Ok(());
        }
        let next_gen = self.generation.get().wrapping_add(1).max(1);
        let (compiled, actions) = compile_menu(next_gen, (self.menu_builder)(cx));
        let changed = *self.compiled_menu.borrow() != compiled;
        if changed {
            let (native_menu, command_map) = build_native_menu(next_gen, &compiled)?;
            if let Some(state) = self.window_state.borrow_mut().as_mut() {
                state.menu = Some(native_menu);
                state.command_map = command_map;
            }
            *self.compiled_menu.borrow_mut() = compiled;
            self.generation.set(next_gen);
            *self.actions.borrow_mut() = actions;
        }
        Ok(())
    }

    fn handle_event(&self, event: TrayEvent, cx: &mut App) {
        if self.closed.get() {
            return;
        }
        match event {
            TrayEvent::Activated => {
                cx.dispatch_action(self.activate_action.as_ref());
                if !self.closed.get()
                    && let Err(err) = self.refresh_menu(cx)
                {
                    log::error!("failed to refresh tray menu after activation: {err:#}");
                }
            }
            TrayEvent::MenuCommand {
                generation,
                item_id,
            } => {
                let action = {
                    let actions = self.actions.borrow();
                    (actions.generation == generation)
                        .then(|| actions.actions.get(&item_id).map(|a| a.boxed_clone()))
                        .flatten()
                };
                if let Some(action) = action {
                    cx.dispatch_action(action.as_ref());
                    if !self.closed.get()
                        && let Err(err) = self.refresh_menu(cx)
                    {
                        log::error!("failed to refresh tray menu after command: {err:#}");
                    }
                }
            }
            TrayEvent::SessionUnlocked => {
                if let Some(cb) = self.on_unlock.as_ref() {
                    cb(cx);
                }
            }
        }
    }

    fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        self.window_state.borrow_mut().take();
    }
}

impl Drop for TrayInner {
    fn drop(&mut self) {
        self.close();
    }
}

fn compile_menu(generation: u64, items: Vec<MenuItem>) -> (Vec<CompiledItem>, ActionTable) {
    let mut next_id = 1_u32;
    let mut actions = HashMap::new();
    let compiled = compile_items(items, &mut next_id, &mut actions);
    (
        compiled,
        ActionTable {
            generation,
            actions,
        },
    )
}

fn compile_items(
    items: Vec<MenuItem>,
    next_id: &mut u32,
    actions: &mut HashMap<u32, Box<dyn Action>>,
) -> Vec<CompiledItem> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let checked = item.is_checked();
        let enabled = !item.is_disabled();
        match item {
            MenuItem::Separator => out.push(CompiledItem::Separator),
            MenuItem::Submenu(menu) => {
                let children = compile_items(menu.items, next_id, actions);
                out.push(CompiledItem::Submenu {
                    label: menu.name.to_string(),
                    enabled,
                    items: children,
                });
            }
            MenuItem::Action { name, action, .. } => {
                let id = *next_id;
                *next_id = next_id.saturating_add(1);
                actions.insert(id, action);
                out.push(CompiledItem::Action {
                    id,
                    label: name.to_string(),
                    checked,
                    enabled,
                });
            }
            MenuItem::SystemMenu(_) => {}
        }
    }
    out
}

fn build_native_menu(generation: u64, items: &[CompiledItem]) -> Result<(NativeMenu, CommandMap)> {
    let menu = NativeMenu::new()?;
    let mut map = CommandMap::new();
    let mut next_cmd = 1_u32;
    append_items(menu.handle, items, generation, &mut next_cmd, &mut map)?;
    Ok((menu, map))
}

fn append_items(
    parent: HMENU,
    items: &[CompiledItem],
    generation: u64,
    next_cmd: &mut u32,
    map: &mut CommandMap,
) -> Result<()> {
    for item in items {
        match item {
            CompiledItem::Separator => {
                unsafe { AppendMenuW(parent, MF_SEPARATOR, 0, PCWSTR::null()) }
                    .context("AppendMenuW separator failed")?;
            }
            CompiledItem::Action {
                id,
                label,
                checked,
                enabled,
            } => {
                let cmd = *next_cmd;
                *next_cmd = next_cmd.saturating_add(1);
                map.insert(cmd, (generation, *id));
                let mut flags = MF_STRING;
                if *checked {
                    flags |= MF_CHECKED;
                }
                if !*enabled {
                    flags |= MF_GRAYED;
                }
                let wide = wide_string(label);
                unsafe { AppendMenuW(parent, flags, cmd as usize, PCWSTR(wide.as_ptr())) }
                    .context("AppendMenuW item failed")?;
            }
            CompiledItem::Submenu {
                label,
                enabled,
                items,
            } => {
                let sub = NativeMenu::new()?;
                append_items(sub.handle, items, generation, next_cmd, map)?;
                let mut flags = MF_POPUP | MF_STRING;
                if !*enabled {
                    flags |= MF_GRAYED;
                }
                let wide = wide_string(label);
                unsafe {
                    AppendMenuW(parent, flags, sub.handle.0 as usize, PCWSTR(wide.as_ptr()))
                }
                .context("AppendMenuW submenu failed")?;
                // 父菜单接管子菜单生命周期
                std::mem::forget(sub);
            }
        }
    }
    Ok(())
}

fn create_rgba_icon(rgba: &[u8], width: u32, height: u32) -> Result<HICON> {
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() != expected {
        bail!("invalid tray icon RGBA buffer size");
    }
    let mut xor = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        xor.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    let mask_stride = (width.div_ceil(32) as usize).saturating_mul(4);
    let and_mask = vec![0_u8; mask_stride.saturating_mul(height as usize)];
    unsafe {
        CreateIcon(
            None,
            width as i32,
            height as i32,
            1,
            32,
            and_mask.as_ptr(),
            xor.as_ptr(),
        )
    }
    .context("CreateIcon for tray failed")
}

fn module_instance() -> Result<HINSTANCE> {
    let module = unsafe { GetModuleHandleW(None) }.context("GetModuleHandleW failed")?;
    Ok(HINSTANCE(module.0))
}

fn taskbar_created_message() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn register_window_class() -> Result<()> {
    static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
    let result = REGISTERED.get_or_init(|| {
        let hinstance = module_instance().map_err(|e| format!("{e:#}"))?;
        let _ = taskbar_created_message();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wndproc),
            hInstance: hinstance,
            lpszClassName: w!("tietie-pet-tray-window-class"),
            ..Default::default()
        };
        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            Err("RegisterClassW for tray window failed".to_string())
        } else {
            Ok(())
        }
    });
    match result {
        Ok(()) => Ok(()),
        Err(msg) => bail!("{msg}"),
    }
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize) };
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
    if let Some(state) = unsafe { state_ptr.as_ref() } {
        if msg == CALLBACK_MESSAGE {
            let mouse_msg = (lparam.0 as u32) & 0xFFFF;
            match mouse_msg {
                WM_LBUTTONUP => {
                    let _ = state.events.try_send(TrayEvent::Activated);
                    return LRESULT(0);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    state.show_menu();
                    return LRESULT(0);
                }
                _ => {}
            }
        } else if msg == WM_WTSSESSION_CHANGE && wparam.0 as u32 == WTS_SESSION_UNLOCK {
            let _ = state.events.try_send(TrayEvent::SessionUnlocked);
            return LRESULT(0);
        } else if msg == taskbar_created_message() && msg != 0 {
            let _ = state.add_notify_icon();
            return LRESULT(0);
        } else if msg == WM_NCDESTROY {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
        }
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn wide_string(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_utf16(text: &str, dst: &mut [u16]) {
    if dst.is_empty() {
        return;
    }
    dst.fill(0);
    let max_units = dst.len() - 1;
    for (slot, unit) in dst.iter_mut().take(max_units).zip(text.encode_utf16()) {
        *slot = unit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Menu, actions};

    actions!(windows_tray_test, [Alpha, Beta]);

    #[test]
    fn compile_menu_preserves_nested_checked_and_disabled_items() {
        let items = vec![
            MenuItem::action("Alpha", Alpha).checked(true),
            MenuItem::separator(),
            MenuItem::submenu(
                Menu::new("Sub").items([MenuItem::action("Beta", Beta).disabled(true)]),
            ),
        ];

        let (compiled, table) = compile_menu(3, items);
        assert_eq!(table.generation, 3);
        assert_eq!(compiled.len(), 3);
        assert!(table.actions.contains_key(&1));
        assert!(table.actions.contains_key(&2));
        match &compiled[0] {
            CompiledItem::Action {
                id,
                label,
                checked,
                enabled,
            } => {
                assert_eq!(*id, 1);
                assert_eq!(label, "Alpha");
                assert!(*checked);
                assert!(*enabled);
            }
            _ => panic!("expected first item to be Action"),
        }
        assert!(matches!(compiled[1], CompiledItem::Separator));
        match &compiled[2] {
            CompiledItem::Submenu { label, items, .. } => {
                assert_eq!(label, "Sub");
                assert_eq!(items.len(), 1);
                assert!(matches!(
                    &items[0],
                    CompiledItem::Action {
                        id: 2,
                        checked: false,
                        enabled: false,
                        ..
                    }
                ));
            }
            _ => panic!("expected third item to be Submenu"),
        }
    }
}
