//! Screen / window capture via GDI + PrintWindow, std only.

use std::ffi::c_void;
use std::ptr;
use std::thread;
use std::time::Duration;

use crate::png::encode_png;
use crate::win32::*;

#[derive(Debug)]
pub struct CaptureError(pub String);

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A top-down BGRA frame (4 bytes/pixel).
#[derive(Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Result<Self, CaptureError> {
        let expected = width.checked_mul(height).and_then(|n| n.checked_mul(4));
        if expected != Some(data.len()) {
            return Err(CaptureError(format!(
                "frame buffer size mismatch: got {}, expected {}",
                data.len(),
                expected.unwrap_or(0)
            )));
        }
        Ok(Self { width, height, data })
    }

    /// BGRA -> interleaved RGB using direct indexing (fast, no pixel structs).
    pub fn to_rgb(&self) -> Vec<u8> {
        let n = self.width * self.height;
        let mut rgb = vec![0u8; n * 3];
        let d = &self.data;
        let mut di = 0usize;
        let mut ri = 0usize;
        for _ in 0..n {
            rgb[ri] = d[di + 2];
            rgb[ri + 1] = d[di + 1];
            rgb[ri + 2] = d[di];
            di += 4;
            ri += 3;
        }
        rgb
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len());
        for chunk in self.data.chunks_exact(4) {
            out.push(chunk[2]);
            out.push(chunk[1]);
            out.push(chunk[0]);
            out.push(chunk[3]);
        }
        out
    }

    pub fn to_png(&self, alpha: bool) -> Result<Vec<u8>, String> {
        let pixels = if alpha { self.to_rgba() } else { self.to_rgb() };
        encode_png(self.width as u32, self.height as u32, &pixels, alpha)
    }

    /// Detect a blank/uniform frame (heuristic for a failed capture).
    ///
    /// Samples a sparse grid and counts how many pixels are pure black or
    /// near-black. Real windows have plenty of non-black content; a failed
    /// PrintWindow is almost entirely black with only a title-bar sliver.
    pub fn looks_blank(&self) -> bool {
        if self.data.len() < 4 {
            return true;
        }
        let total_pixels = self.data.len() / 4;
        let step = (total_pixels / 2048).max(1);
        let mut sampled = 0usize;
        let mut black = 0usize;
        let mut i = 0usize;
        while i < total_pixels {
            let p = i * 4;
            // Consider a pixel "black" if all channels are very dark.
            if self.data[p] < 16 && self.data[p + 1] < 16 && self.data[p + 2] < 16 {
                black += 1;
            }
            sampled += 1;
            i += step;
        }
        // >92% near-black => treat as a failed/blank capture.
        sampled > 0 && black * 100 / sampled > 92
    }
}

fn get_dib_bits(mem_dc: HDC, bitmap: HBITMAP, w: i32, h: i32) -> Result<Frame, CaptureError> {
    let mut header = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h, // negative => top-down DIB
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let buf_size = (w as usize) * (h as usize) * 4;
    let mut buf = vec![0u8; buf_size];
    let got = unsafe {
        GetDIBits(
            mem_dc,
            bitmap,
            0,
            h as u32,
            buf.as_mut_ptr() as *mut c_void,
            &mut header,
            DIB_RGB_COLORS,
        )
    };
    if got != h {
        return Err(CaptureError(format!(
            "GetDIBits returned {} scanlines, expected {}",
            got, h
        )));
    }
    Frame::new(w as usize, h as usize, buf)
}

/// BitBlt a rectangle from a source DC into a Frame.
fn blit_region(src_dc: HDC, x: i32, y: i32, w: i32, h: i32) -> Result<Frame, CaptureError> {
    if w <= 0 || h <= 0 {
        return Err(CaptureError(format!("invalid capture size {}x{}", w, h)));
    }
    unsafe {
        let mem_dc = CreateCompatibleDC(src_dc);
        if mem_dc == 0 {
            return Err(CaptureError("CreateCompatibleDC failed".into()));
        }
        let bitmap = CreateCompatibleBitmap(src_dc, w, h);
        if bitmap == 0 {
            DeleteDC(mem_dc);
            return Err(CaptureError("CreateCompatibleBitmap failed".into()));
        }
        let old = SelectObject(mem_dc, bitmap);
        let ok = BitBlt(mem_dc, 0, 0, w, h, src_dc, x, y, SRCCOPY | CAPTUREBLT);
        let result = if ok != 0 {
            get_dib_bits(mem_dc, bitmap, w, h)
        } else {
            Err(CaptureError(format!(
                "BitBlt failed (err={})",
                GetLastError()
            )))
        };
        SelectObject(mem_dc, old);
        DeleteObject(bitmap);
        DeleteDC(mem_dc);
        result
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ScreenInfo {
    pub primary_width: i32,
    pub primary_height: i32,
    pub virtual_x: i32,
    pub virtual_y: i32,
    pub virtual_width: i32,
    pub virtual_height: i32,
    pub monitors: i32,
}

pub fn screen_info() -> ScreenInfo {
    unsafe {
        ScreenInfo {
            primary_width: GetSystemMetrics(SM_CXSCREEN),
            primary_height: GetSystemMetrics(SM_CYSCREEN),
            virtual_x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            virtual_y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            virtual_width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            virtual_height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
            monitors: GetSystemMetrics(SM_CMONITORS),
        }
    }
}

pub fn capture_region(x: i32, y: i32, w: i32, h: i32) -> Result<Frame, CaptureError> {
    unsafe {
        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            return Err(CaptureError("GetDC(0) failed".into()));
        }
        let result = blit_region(screen_dc, x, y, w, h);
        ReleaseDC(0, screen_dc);
        result
    }
}

pub fn capture_screen(all_monitors: bool) -> Result<Frame, CaptureError> {
    let info = screen_info();
    if all_monitors {
        capture_region(info.virtual_x, info.virtual_y, info.virtual_width, info.virtual_height)
    } else {
        capture_region(0, 0, info.primary_width, info.primary_height)
    }
}

/// Capture a window by handle. Handles minimized windows:
///   1. Query the normal (restored) rectangle from WINDOWPLACEMENT.
///   2. Try PrintWindow(PW_RENDERFULLCONTENT) directly.
///   3. If blank/failed, temporarily restore the window without activating,
///      push it to the bottom of the Z order, retry, then re-minimize.
pub fn capture_window(hwnd: HWND, allow_restore: bool) -> Result<Frame, CaptureError> {
    unsafe {
        if IsWindow(hwnd) == 0 {
            return Err(CaptureError(format!("invalid HWND {}", hwnd)));
        }

        let mut placement: WINDOWPLACEMENT = std::mem::zeroed();
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(hwnd, &mut placement) == 0 {
            return Err(CaptureError("GetWindowPlacement failed".into()));
        }
        // Prefer the normal rect; fall back to current rect.
        let mut rect = placement.rcNormalPosition;
        if rect.width() <= 0 || rect.height() <= 0 {
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return Err(CaptureError("GetWindowRect failed".into()));
            }
        }
        let w = rect.width();
        let h = rect.height();
        if w <= 0 || h <= 0 {
            return Err(CaptureError(format!("window has no area: {}x{}", w, h)));
        }

        // Attempt 1: PrintWindow direct. Works for many classic/GDI apps and
        // is the fastest path (no DWM thumbnail setup).
        let first = print_window_frame(hwnd, w, h);
        if let Ok(ref frame) = first {
            if !frame.looks_blank() {
                return Ok(frame.clone());
            }
        }

        // Attempt 2 (default): restore + activate + on-screen blit.
        // For minimized windows, DWM thumbnails and PrintWindow both return
        // black, so the only way to get real composited pixels is to briefly
        // restore & activate the window (which puts it at the top of the Z
        // order), blit its rectangle, then re-minimize. This may cause a
        // brief flicker; use --no-restore to skip it.
        if allow_restore {
            let was_minimized = IsIconic(hwnd) != 0;
            ShowWindow(hwnd, SW_RESTORE);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            thread::sleep(Duration::from_millis(250));

            // Re-query the live rect after restore (position may have changed).
            let mut live = rect;
            if GetWindowRect(hwnd, &mut live) != 0 && live.width() > 0 && live.height() > 0 {
                rect = live;
            }
            let lw = rect.width();
            let lh = rect.height();

            let grabbed = capture_region(rect.left, rect.top, lw, lh);

            // Re-minimize to restore the original state.
            if was_minimized {
                ShowWindow(hwnd, SW_MINIMIZE);
            }

            if let Ok(ref frame) = grabbed {
                if !frame.looks_blank() {
                    return Ok(frame.clone());
                }
            }
            // If the screen grab was blank, fall through to PrintWindow result.
            if let Ok(frame) = grabbed {
                return Ok(frame);
            }
        }

        // Fallback: return whatever PrintWindow produced (possibly blank) or
        // its error. With --no-restore we never restore/activate the window.
        match first {
            Ok(frame) => Ok(frame),
            Err(e) => Err(e),
        }
    }
}

fn print_window_frame(hwnd: HWND, w: i32, h: i32) -> Result<Frame, CaptureError> {
    unsafe {
        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            return Err(CaptureError("GetDC(0) failed".into()));
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bitmap = CreateCompatibleBitmap(screen_dc, w, h);
        if mem_dc == 0 || bitmap == 0 {
            if bitmap != 0 { DeleteObject(bitmap); }
            if mem_dc != 0 { DeleteDC(mem_dc); }
            ReleaseDC(0, screen_dc);
            return Err(CaptureError("failed to allocate memory DC/bitmap".into()));
        }
        let old = SelectObject(mem_dc, bitmap);
        let ok = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT);
        let result = if ok != 0 {
            get_dib_bits(mem_dc, bitmap, w, h)
        } else {
            Err(CaptureError(format!("PrintWindow failed (err={})", GetLastError())))
        };
        SelectObject(mem_dc, old);
        DeleteObject(bitmap);
        DeleteDC(mem_dc);
        ReleaseDC(0, screen_dc);
        result
    }
}

/// Copy a BGRA frame to the Windows clipboard as CF_DIB.
pub fn copy_to_clipboard(frame: &Frame) -> Result<(), CaptureError> {
    unsafe {
        if OpenClipboard(0) == 0 {
            return Err(CaptureError("OpenClipboard failed".into()));
        }
        EmptyClipboard();

        let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
        let row = frame.width * 4;
        let mut flipped = vec![0u8; frame.data.len()];
        for y in 0..frame.height {
            let src = (frame.height - 1 - y) * row;
            flipped[y * row..(y + 1) * row].copy_from_slice(&frame.data[src..src + row]);
        }
        let header = BITMAPINFOHEADER {
            biSize: header_size as u32,
            biWidth: frame.width as i32,
            biHeight: frame.height as i32, // positive => bottom-up for CF_DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut payload = Vec::with_capacity(header_size + flipped.len());
        payload.extend_from_slice(std::slice::from_raw_parts(
            &header as *const _ as *const u8,
            header_size,
        ));
        payload.extend_from_slice(&flipped);

        let hmem = GlobalAlloc(GMEM_MOVEABLE, payload.len());
        if hmem == 0 {
            CloseClipboard();
            return Err(CaptureError("GlobalAlloc failed".into()));
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return Err(CaptureError("GlobalLock failed".into()));
        }
        ptr::copy_nonoverlapping(payload.as_ptr(), ptr as *mut u8, payload.len());
        GlobalUnlock(hmem);
        if SetClipboardData(CF_DIB, hmem) == 0 {
            GlobalFree(hmem);
            CloseClipboard();
            return Err(CaptureError("SetClipboardData failed".into()));
        }
        CloseClipboard();
        Ok(())
    }
}
