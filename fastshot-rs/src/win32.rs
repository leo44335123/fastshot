//! Minimal Win32 FFI declarations -- zero external crates, std only.
//!
//! Only the functions structs that fastshot needs are declared. All handles
//! are pointer-sized integers (`isize`) so the code is 64-bit safe.

#![allow(non_snake_case, dead_code)]

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

pub type HWND = isize;
pub type HDC = isize;
pub type HBITMAP = isize;
pub type HGDIOBJ = isize;
pub type HGLOBAL = isize;
pub type LPARAM = isize;
pub type BOOL = i32;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WINDOWPLACEMENT {
    pub length: u32,
    pub flags: u32,
    pub showCmd: u32,
    pub ptMinPosition: POINT,
    pub ptMaxPosition: POINT,
    pub rcNormalPosition: RECT,
}

pub type WNDENUMPROC = Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>;

/// MSG struct for the helper-window message pump used by DWM thumbnails.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: usize,
    pub lParam: isize,
    pub time: u32,
    pub pt: POINT,
}

/// WNDCLASSW for registering the off-screen helper window.
#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: isize,
    pub hIcon: isize,
    pub hCursor: isize,
    pub hbrBackground: isize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}

/// DWM_THUMBNAIL_PROPERTIES (48 bytes on x64 with repr(C) layout).
#[repr(C)]
pub struct DWM_THUMBNAIL_PROPERTIES {
    pub dwFlags: u32,
    pub rcDestination: RECT,
    pub rcSource: RECT,
    pub opacity: u8,
    pub fVisible: i32,
    pub fSourceClientAreaOnly: i32,
}

pub type HTHUMBNAIL = isize;

// Constants
pub const SRCCOPY: u32 = 0x00CC0020;
pub const CAPTUREBLT: u32 = 0x40000000;
pub const DIB_RGB_COLORS: u32 = 0;
pub const BI_RGB: u32 = 0;

pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const SM_XVIRTUALSCREEN: i32 = 76;
pub const SM_YVIRTUALSCREEN: i32 = 77;
pub const SM_CXVIRTUALSCREEN: i32 = 78;
pub const SM_CYVIRTUALSCREEN: i32 = 79;
pub const SM_CMONITORS: i32 = 80;

pub const SW_MINIMIZE: i32 = 6;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const SW_RESTORE: i32 = 9;

pub const HWND_TOP: HWND = 0;
pub const HWND_BOTTOM: HWND = 1;
pub const HWND_TOPMOST: HWND = -1;
pub const HWND_NOTOPMOST: HWND = -2;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;

pub const PW_RENDERFULLCONTENT: u32 = 0x00000002;

pub const GMEM_MOVEABLE: u32 = 0x0002;
pub const CF_DIB: u32 = 8;

#[link(name = "user32")]
extern "system" {
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    pub fn SetProcessDPIAware() -> BOOL;
    pub fn IsWindow(hWnd: HWND) -> BOOL;
    pub fn IsWindowVisible(hWnd: HWND) -> BOOL;
    pub fn IsIconic(hWnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn GetWindowPlacement(hWnd: HWND, lpwndpl: *mut WINDOWPLACEMENT) -> BOOL;
    pub fn GetWindowTextLengthW(hWnd: HWND) -> i32;
    pub fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    pub fn EnumWindows(lpEnumFunc: WNDENUMPROC, lParam: LPARAM) -> BOOL;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn BringWindowToTop(hWnd: HWND) -> BOOL;
    pub fn SetWindowPos(hWnd: HWND, hWndInsertAfter: HWND, x: i32, y: i32, cx: i32, cy: i32, uFlags: u32) -> BOOL;
    pub fn PrintWindow(hwnd: HWND, hdcBlt: HDC, nFlags: u32) -> BOOL;
    pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(dwExStyle: u32, lpClassName: *const u16, lpWindowName: *const u16,
                           dwStyle: u32, x: i32, y: i32, w: i32, h: i32,
                           hWndParent: HWND, hMenu: isize, hInstance: isize, lpParam: *mut c_void) -> HWND;
    pub fn DestroyWindow(hWnd: HWND) -> BOOL;
    pub fn DefWindowProcW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn PeekMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32, wRemoveMsg: u32) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn GetWindowDC(hWnd: HWND) -> HDC;
    pub fn OpenClipboard(hWndNewOwner: HWND) -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn SetClipboardData(uFormat: u32, hMem: HGLOBAL) -> HGLOBAL;
    pub fn CloseClipboard() -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn GetAsyncKeyState(vKey: i32) -> i16;
}

/// Virtual key codes used by the recorder.
pub const VK_Q: i32 = 0x51;
pub const VK_ESCAPE: i32 = 0x1B;

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, nWidth: i32, nHeight: i32) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, hgdiobj: HGDIOBJ) -> HGDIOBJ;
    pub fn BitBlt(hdc: HDC, x: i32, y: i32, w: i32, h: i32, hdcSrc: HDC, x1: i32, y1: i32, rop: u32) -> BOOL;
    pub fn GetDIBits(hdc: HDC, hbmp: HBITMAP, uStartScan: u32, cScanLines: u32, lpvBits: *mut c_void, lpbmi: *mut BITMAPINFOHEADER, uUsage: u32) -> i32;
    pub fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> HGLOBAL;
    pub fn GlobalLock(hMem: HGLOBAL) -> *mut c_void;
    pub fn GlobalUnlock(hMem: HGLOBAL) -> BOOL;
    pub fn GlobalFree(hMem: HGLOBAL) -> HGLOBAL;
}

#[link(name = "shcore")]
extern "system" {
    /// 2 = PROCESS_PER_MONITOR_DPI_AWARE
    pub fn SetProcessDpiAwareness(value: i32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    /// Register a DWM thumbnail from hwndSource rendered into hwndDestination.
    pub fn DwmRegisterThumbnail(hwndDestination: HWND, hwndSource: HWND, phThumbnailId: *mut HTHUMBNAIL) -> i32;
    pub fn DwmUnregisterThumbnail(hThumbnailId: HTHUMBNAIL) -> i32;
    pub fn DwmUpdateThumbnailProperties(hThumbnailId: HTHUMBNAIL, lpdwtnProperties: *const DWM_THUMBNAIL_PROPERTIES) -> i32;
    pub fn DwmQueryThumbnailSourceSize(hThumbnailId: HTHUMBNAIL, pSize: *mut SIZE) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

pub const DWM_TNP_RECTDESTINATION: u32 = 0x00000001;
pub const DWM_TNP_VISIBLE: u32 = 0x00000008;
pub const DWM_TNP_OPACITY: u32 = 0x00000004;
pub const DWM_TNP_SOURCECLIENTAREAONLY: u32 = 0x00000010;

// PeekMessageW remove flags
pub const PM_REMOVE: u32 = 0x0001;
// Window styles for the off-screen helper
pub const WS_POPUP: u32 = 0x80000000;
pub const WS_VISIBLE: u32 = 0x10000000;

/// Enable per-monitor DPI awareness; returns which API succeeded.
pub fn enable_dpi_awareness() -> &'static str {
    unsafe {
        if SetProcessDpiAwareness(2) == 0 {
            return "SetProcessDpiAwareness(per-monitor)";
        }
        if SetProcessDPIAware() != 0 {
            return "SetProcessDPIAware";
        }
    }
    "none"
}

/// Read a window title as UTF-8 (lossy for odd surrogate pairs).
pub fn window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

/// Convert a Rust &str to a NUL-terminated UTF-16 buffer for Win32 W APIs.
pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub title: String,
    pub rect: RECT,
}

/// Enumerate visible top-level windows that have a non-empty title.
pub fn list_windows() -> Vec<WindowInfo> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam as *mut Vec<WindowInfo>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let title = window_title(hwnd);
        if title.is_empty() {
            return 1;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 || rect.width() <= 0 || rect.height() == 0 {
            return 1;
        }
        out.push(WindowInfo { hwnd, title, rect });
        1
    }

    let mut out: Vec<WindowInfo> = Vec::new();
    unsafe {
        EnumWindows(Some(cb), &mut out as *mut _ as LPARAM);
    }
    out
}

/// Find the first visible window whose title contains `needle` (case-insensitive).
pub fn find_window(needle: &str) -> Option<WindowInfo> {
    let lower = needle.to_lowercase();
    list_windows()
        .into_iter()
        .find(|w| w.title.to_lowercase().contains(&lower))
}
