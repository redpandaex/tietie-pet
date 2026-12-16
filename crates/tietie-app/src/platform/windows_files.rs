//! Windows 11 原生文件操作工具：
//! - 安全送入回收站（`SHFileOperationW` + `FOF_ALLOWUNDO`，可随时撤销还原）；
//! - 写入系统文件剪贴板（`CF_HDROP`，可直接 `Ctrl+V` 粘贴真实文件到微信/浏览器/资源管理器）；
//! - 原生 OLE 向外拖出文件（`IDataObject` + `IDropSource` + `DoDragDrop`，从随身中转兜直接拖进任意外部软件）。

use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail};
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC, E_NOTIMPL,
    GlobalFree, HGLOBAL, POINT, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{
    ADVF_ONLYONCE, DATADIR_GET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IDataObject,
    IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DoDragDrop, IDropSource,
    IDropSource_Impl, OleInitialize,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
use windows::Win32::UI::Shell::{
    DROPFILES, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    SHCreateStdEnumFmtEtc, SHFileOperationW, SHFILEOPSTRUCTW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{BOOL, PCWSTR, implement, w};

/// 检测当前是否按住 Shift（按住 Shift 拖文件给小熊 = 揉纸团安全进回收站）。
pub fn is_shift_key_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 }
}

/// 将指定文件/文件夹安全送入 Windows 回收站（可从回收站还原）。
pub fn send_paths_to_recycle_bin(paths: &[PathBuf]) -> Result<usize> {
    let existing: Vec<&PathBuf> = paths.iter().filter(|p| p.exists()).collect();
    if existing.is_empty() {
        return Ok(0);
    }
    let mut wide: Vec<u16> = Vec::new();
    for path in &existing {
        let s = path.to_string_lossy();
        wide.extend(s.encode_utf16());
        wide.push(0);
    }
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() {
        bail!("SHFileOperationW failed with code {code}");
    }
    Ok(existing.len())
}

/// 将文件列表以 `CF_HDROP` 写入系统剪贴板，支持直接 `Ctrl+V` 粘贴到任意软件。
///
/// 使用临时消息窗口作为有效剪贴板所有者（避开 `OpenClipboard(None)` + `EmptyClipboard` 的所有权陷阱），
/// 并在被其他软件短暂占用时自动重试。
pub fn copy_paths_to_clipboard(paths: &[PathBuf]) -> Result<()> {
    let hglobal = build_hdrop_global(paths)?;
    unsafe {
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .ok();
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(owner).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        if !opened {
            if let Some(hwnd) = owner {
                let _ = DestroyWindow(hwnd);
            }
            let _ = GlobalFree(Some(hglobal));
            bail!("OpenClipboard failed after retries");
        }
        let _ = EmptyClipboard();
        let set_res = SetClipboardData(
            CF_HDROP.0 as u32,
            Some(windows::Win32::Foundation::HANDLE(hglobal.0)),
        );
        let _ = CloseClipboard();
        if let Some(hwnd) = owner {
            let _ = DestroyWindow(hwnd);
        }
        if set_res.is_err() {
            let _ = GlobalFree(Some(hglobal));
            bail!("SetClipboardData(CF_HDROP) failed");
        }
    }
    Ok(())
}

/// 在资源管理器中定位并选中目标文件。
pub fn reveal_in_explorer(path: &Path) {
    let arg = format!("/select,{}", path.display());
    let _ = Command::new("explorer.exe").arg(arg).spawn();
}

/// 启动原生 Windows OLE 文件向外拖拽会话（可将随身中转兜里的文件直接拖进微信/浏览器/桌面）。
pub fn start_outbound_file_drag(paths: &[PathBuf]) -> Result<bool> {
    let existing: Vec<PathBuf> = paths.iter().filter(|p| p.exists()).cloned().collect();
    if existing.is_empty() {
        return Ok(false);
    }
    unsafe {
        let _ = OleInitialize(None);
    }
    let data_obj: IDataObject = HdropDataObject { paths: existing }.into();
    let drop_source: IDropSource = SimpleDropSource.into();
    let mut effect = DROPEFFECT(0);
    let hr = unsafe {
        DoDragDrop(
            &data_obj,
            &drop_source,
            DROPEFFECT_COPY | DROPEFFECT_MOVE,
            &mut effect,
        )
    };
    Ok(hr == DRAGDROP_S_DROP)
}

fn build_hdrop_global(paths: &[PathBuf]) -> Result<HGLOBAL> {
    let existing: Vec<&PathBuf> = paths.iter().filter(|p| p.exists()).collect();
    if existing.is_empty() {
        bail!("no existing paths for CF_HDROP");
    }
    let mut wide: Vec<u16> = Vec::new();
    for path in existing {
        let normalized = path
            .canonicalize()
            .ok()
            .map(|p| {
                let s = p.to_string_lossy().into_owned();
                s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
            })
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        wide.extend(normalized.encode_utf16());
        wide.push(0);
    }
    wide.push(0);

    let header_bytes = size_of::<DROPFILES>();
    let total_bytes = header_bytes + wide.len() * size_of::<u16>();
    let hglobal = unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes) }
        .context("GlobalAlloc for DROPFILES failed")?;
    let ptr = unsafe { GlobalLock(hglobal) } as *mut u8;
    if ptr.is_null() {
        let _ = unsafe { GlobalFree(Some(hglobal)) };
        bail!("GlobalLock failed");
    }
    unsafe {
        let header = DROPFILES {
            pFiles: header_bytes as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: BOOL(0),
            fWide: BOOL(1),
        };
        std::ptr::write_unaligned(ptr as *mut DROPFILES, header);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            ptr.add(header_bytes),
            wide.len() * size_of::<u16>(),
        );
        let _ = GlobalUnlock(hglobal);
    }
    Ok(hglobal)
}

#[implement(IDropSource)]
struct SimpleDropSource;

impl IDropSource_Impl for SimpleDropSource_Impl {
    fn QueryContinueDrag(
        &self,
        fescapepressed: BOOL,
        grfkeystate: MODIFIERKEYS_FLAGS,
    ) -> windows::core::HRESULT {
        if fescapepressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> windows::core::HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[implement(IDataObject)]
struct HdropDataObject {
    paths: Vec<PathBuf>,
}

fn is_hdrop_format(fmt: *const FORMATETC) -> bool {
    let Some(fmt) = (unsafe { fmt.as_ref() }) else {
        return false;
    };
    fmt.cfFormat == CF_HDROP.0
        && (fmt.dwAspect & DVASPECT_CONTENT.0) != 0
        && (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0
}

impl IDataObject_Impl for HdropDataObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
        if !is_hdrop_format(pformatetcin) {
            return Err(DV_E_FORMATETC.into());
        }
        let hglobal = build_hdrop_global(&self.paths).map_err(|_| DV_E_FORMATETC)?;
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: hglobal },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *mut STGMEDIUM,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> windows::core::HRESULT {
        if is_hdrop_format(pformatetc) {
            S_OK
        } else {
            DV_E_FORMATETC
        }
    }

    fn GetCanonicalFormatEtc(
        &self,
        _pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> windows::core::HRESULT {
        if let Some(out) = unsafe { pformatetcout.as_mut() } {
            out.ptd = std::ptr::null_mut();
        }
        S_FALSE
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> windows::core::Result<IEnumFORMATETC> {
        if dwdirection != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let fmts = [FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        }];
        unsafe { SHCreateStdEnumFmtEtc(&fmts) }
    }

    fn DAdvise(
        &self,
        _pformatetc: *const FORMATETC,
        _advf: u32,
        _padvsink: windows::core::Ref<'_, IAdviseSink>,
    ) -> windows::core::Result<u32> {
        let _ = ADVF_ONLYONCE;
        Err(E_NOTIMPL.into())
    }

    fn DUnadvise(&self, _dwconnection: u32) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
        Err(E_NOTIMPL.into())
    }
}
