"""Zero-dependency screen capture via the Windows GDI API.

Why GDI + ctypes instead of Pillow/pyautogui/mss:
  * no third-party package to install (works on a bare Python)
  * BitBlt is a single native blit -- one screen copy, minimal overhead
  * full control over DPI awareness and the virtual-desktop rectangle

Only Windows is implemented. Other platforms raise :class:`CaptureError` with
an explicit message rather than silently returning a blank image.
"""
from __future__ import annotations

import ctypes
from ctypes import wintypes
from dataclasses import dataclass

from .png import encode_png

IS_WINDOWS = __import__("sys").platform == "win32"


class CaptureError(RuntimeError):
    """Raised when a capture cannot be completed."""


@dataclass
class Frame:
    """A top-down BGRA pixel buffer returned by GDI."""

    width: int
    height: int
    data: bytes  # top-down, 4 bytes/pixel, order B,G,R,A

    def __post_init__(self) -> None:
        expected = self.width * self.height * 4
        if len(self.data) != expected:
            raise ValueError(
                f"frame buffer size mismatch: got {len(self.data)}, expected {expected}"
            )

    def to_rgb(self) -> bytes:
        """BGRA -> RGB using stride slicing (C-speed, no Python pixel loop)."""
        bgra = self.data
        rgb = bytearray(self.width * self.height * 3)
        rgb[0::3] = bgra[2::4]
        rgb[1::3] = bgra[1::4]
        rgb[2::3] = bgra[0::4]
        return bytes(rgb)

    def to_rgba(self) -> bytes:
        """BGRA -> RGBA."""
        bgra = self.data
        rgba = bytearray(self.width * self.height * 4)
        rgba[0::4] = bgra[2::4]
        rgba[1::4] = bgra[1::4]
        rgba[2::4] = bgra[0::4]
        rgba[3::4] = bgra[3::4]
        return bytes(rgba)

    def to_png(self, *, compress_level: int = 6, alpha: bool = False) -> bytes:
        if alpha:
            return encode_png(
                self.width, self.height, self.to_rgba(),
                has_alpha=True, compress_level=compress_level,
            )
        return encode_png(
            self.width, self.height, self.to_rgb(),
            has_alpha=False, compress_level=compress_level,
        )


# ---------------------------------------------------------------------------
# Win32 bindings
# ---------------------------------------------------------------------------
class _BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


class _RECT(ctypes.Structure):
    _fields_ = [
        ("left", wintypes.LONG),
        ("top", wintypes.LONG),
        ("right", wintypes.LONG),
        ("bottom", wintypes.LONG),
    ]


class _POINT(ctypes.Structure):
    _fields_ = [("x", wintypes.LONG), ("y", wintypes.LONG)]


# wintypes has no WNDENUMPROC; define the callback signature ourselves.
_WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

_SRCCOPY = 0x00CC0020
_CAPTUREBLT = 0x40000000  # include layered (semi-transparent) windows
_DIB_RGB_COLORS = 0
_BI_RGB = 0

# System metrics indices
_SM_CXSCREEN, _SM_CYSCREEN = 0, 1
_SM_XVIRTUALSCREEN, _SM_YVIRTUALSCREEN = 76, 77
_SM_CXVIRTUALSCREEN, _SM_CYVIRTUALSCREEN = 78, 79
_SM_CMONITORS = 80


def _require_windows() -> None:
    if not IS_WINDOWS:
        raise CaptureError(
            "fastshot screen capture is Windows-only in this build "
            "(GDI backend); no fake/blank image will be returned."
        )


def _bind() -> tuple:
    """Bind Win32 functions with correct 64-bit-safe signatures."""
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)

    user32.GetSystemMetrics.argtypes = [ctypes.c_int]
    user32.GetSystemMetrics.restype = ctypes.c_int

    user32.GetDC.argtypes = [wintypes.HWND]
    user32.GetDC.restype = wintypes.HDC
    user32.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
    user32.ReleaseDC.restype = ctypes.c_int

    gdi32.CreateCompatibleDC.argtypes = [wintypes.HDC]
    gdi32.CreateCompatibleDC.restype = wintypes.HDC
    gdi32.CreateCompatibleBitmap.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int]
    gdi32.CreateCompatibleBitmap.restype = wintypes.HBITMAP
    gdi32.SelectObject.argtypes = [wintypes.HDC, wintypes.HGDIOBJ]
    gdi32.SelectObject.restype = wintypes.HGDIOBJ
    gdi32.BitBlt.argtypes = [
        wintypes.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
        wintypes.HDC, ctypes.c_int, ctypes.c_int, wintypes.DWORD,
    ]
    gdi32.BitBlt.restype = wintypes.BOOL
    gdi32.GetDIBits.argtypes = [
        wintypes.HDC, wintypes.HBITMAP, wintypes.UINT, wintypes.UINT,
        ctypes.c_void_p, ctypes.POINTER(_BITMAPINFOHEADER), wintypes.UINT,
    ]
    gdi32.GetDIBits.restype = ctypes.c_int
    gdi32.DeleteObject.argtypes = [wintypes.HGDIOBJ]
    gdi32.DeleteObject.restype = wintypes.BOOL
    gdi32.DeleteDC.argtypes = [wintypes.HDC]
    gdi32.DeleteDC.restype = wintypes.BOOL

    user32.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
    user32.PrintWindow.restype = wintypes.BOOL
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    user32.IsWindowVisible.restype = wintypes.BOOL
    user32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
    user32.GetWindowTextLengthW.restype = ctypes.c_int
    user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    user32.GetWindowTextW.restype = ctypes.c_int
    user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(_RECT)]
    user32.GetWindowRect.restype = wintypes.BOOL
    user32.EnumWindows.argtypes = [_WNDENUMPROC, wintypes.LPARAM]
    user32.EnumWindows.restype = wintypes.BOOL
    return user32, gdi32


def enable_dpi_awareness() -> str:
    """Opt the process into per-monitor DPI awareness.

    Without this, Windows lies about screen coordinates on scaled displays and
    captures come out cropped/blurry. Returns which API succeeded.
    """
    _require_windows()
    try:
        shcore = ctypes.WinDLL("shcore")
        # 2 = PROCESS_PER_MONITOR_DPI_AWARE
        if shcore.SetProcessDpiAwareness(2) == 0:
            return "SetProcessDpiAwareness(per-monitor)"
    except (OSError, AttributeError):
        pass
    try:
        user32 = ctypes.WinDLL("user32")
        if user32.SetProcessDPIAware():
            return "SetProcessDPIAware"
    except (OSError, AttributeError):
        pass
    return "none (API unavailable; coordinates may be DPI-scaled)"


def screen_info() -> dict:
    """Report primary and virtual-desktop geometry plus monitor count."""
    _require_windows()
    u, _ = _bind()
    return {
        "primary_width": u.GetSystemMetrics(_SM_CXSCREEN),
        "primary_height": u.GetSystemMetrics(_SM_CYSCREEN),
        "virtual_x": u.GetSystemMetrics(_SM_XVIRTUALSCREEN),
        "virtual_y": u.GetSystemMetrics(_SM_YVIRTUALSCREEN),
        "virtual_width": u.GetSystemMetrics(_SM_CXVIRTUALSCREEN),
        "virtual_height": u.GetSystemMetrics(_SM_CYVIRTUALSCREEN),
        "monitors": u.GetSystemMetrics(_SM_CMONITORS),
    }


def _blit_to_frame(src_dc: int, x: int, y: int, w: int, h: int,
                   gdi32, *, use_capture_blt: bool = True) -> Frame:
    """BitBlt a screen DC region into a top-down BGRA Frame."""
    if w <= 0 or h <= 0:
        raise CaptureError(f"invalid capture size {w}x{h}")

    mem_dc = gdi32.CreateCompatibleDC(src_dc)
    if not mem_dc:
        raise CaptureError(f"CreateCompatibleDC failed: {ctypes.get_last_error()}")
    bitmap = gdi32.CreateCompatibleBitmap(src_dc, w, h)
    if not bitmap:
        gdi32.DeleteDC(mem_dc)
        raise CaptureError(f"CreateCompatibleBitmap failed: {ctypes.get_last_error()}")

    old = gdi32.SelectObject(mem_dc, bitmap)
    flags = _SRCCOPY | (_CAPTUREBLT if use_capture_blt else 0)
    ok = gdi32.BitBlt(mem_dc, 0, 0, w, h, src_dc, x, y, flags)

    frame: Frame | None = None
    if ok:
        header = _BITMAPINFOHEADER()
        header.biSize = ctypes.sizeof(_BITMAPINFOHEADER)
        header.biWidth = w
        header.biHeight = -h  # negative => top-down rows
        header.biPlanes = 1
        header.biBitCount = 32
        header.biCompression = _BI_RGB

        buf = ctypes.create_string_buffer(w * h * 4)
        got = gdi32.GetDIBits(
            mem_dc, bitmap, 0, h, buf, ctypes.byref(header), _DIB_RGB_COLORS
        )
        if got == h:
            frame = Frame(width=w, height=h, data=bytes(buf))
        else:
            raise CaptureError(
                f"GetDIBits returned {got} scanlines, expected {h} "
                f"(err={ctypes.get_last_error()})"
            )
    else:
        raise CaptureError(f"BitBlt failed (err={ctypes.get_last_error()})")

    gdi32.SelectObject(mem_dc, old)
    gdi32.DeleteObject(bitmap)
    gdi32.DeleteDC(mem_dc)
    return frame


def capture_region(x: int, y: int, w: int, h: int) -> Frame:
    """Capture an arbitrary rectangle in virtual-desktop coordinates."""
    _require_windows()
    u, g = _bind()
    screen_dc = u.GetDC(0)
    if not screen_dc:
        raise CaptureError("GetDC(0) failed")
    try:
        return _blit_to_frame(screen_dc, x, y, w, h, g)
    finally:
        u.ReleaseDC(0, screen_dc)


def capture_screen(*, all_monitors: bool = False) -> Frame:
    """Capture the primary screen, or the whole virtual desktop."""
    info = screen_info()
    if all_monitors:
        return capture_region(
            info["virtual_x"], info["virtual_y"],
            info["virtual_width"], info["virtual_height"],
        )
    return capture_region(0, 0, info["primary_width"], info["primary_height"])


def list_windows(*, visible_only: bool = True, min_width: int = 1) -> list[dict]:
    """Enumerate top-level windows with a non-empty title."""
    _require_windows()
    u, _ = _bind()
    found: list[dict] = []

    @_WNDENUMPROC
    def _cb(hwnd, _lparam):
        if visible_only and not u.IsWindowVisible(hwnd):
            return True
        length = u.GetWindowTextLengthW(hwnd)
        if length <= 0:
            return True
        title_buf = ctypes.create_unicode_buffer(length + 1)
        u.GetWindowTextW(hwnd, title_buf, length + 1)
        title = title_buf.value
        if not title:
            return True
        rect = _RECT()
        if not u.GetWindowRect(hwnd, ctypes.byref(rect)):
            return True
        width, height = rect.right - rect.left, rect.bottom - rect.top
        if width < min_width or height < min_width:
            return True
        found.append({
            "hwnd": int(hwnd), "title": title,
            "x": rect.left, "y": rect.top, "width": width, "height": height,
        })
        return True

    u.EnumWindows(_cb, 0)
    return found


def find_window(title_substr: str) -> dict:
    """Find the first visible window whose title contains ``title_substr``."""
    needle = title_substr.casefold()
    for win in list_windows():
        if needle in win["title"].casefold():
            return win
    raise CaptureError(f"no visible window with title containing {title_substr!r}")


def capture_window(hwnd: int, *, method: str = "printwindow") -> Frame:
    """Capture a window by handle.

    ``printwindow`` uses PrintWindow(PW_RENDERFULLCONTENT) so background
    windows can be captured; ``screen`` just blits the on-screen rectangle.
    """
    _require_windows()
    u, g = _bind()
    if not u.IsWindowVisible(hwnd):
        raise CaptureError(f"window {hwnd} is not visible")
    rect = _RECT()
    if not u.GetWindowRect(hwnd, ctypes.byref(rect)):
        raise CaptureError(f"GetWindowRect failed for {hwnd}")
    w, h = rect.right - rect.left, rect.bottom - rect.top

    screen_dc = u.GetDC(0)
    if not screen_dc:
        raise CaptureError("GetDC(0) failed")
    mem_dc = g.CreateCompatibleDC(screen_dc)
    bitmap = g.CreateCompatibleBitmap(screen_dc, w, h)
    if not mem_dc or not bitmap:
        raise CaptureError("failed to allocate memory DC/bitmap")
    old = g.SelectObject(mem_dc, bitmap)

    try:
        if method == "screen":
            ok = g.BitBlt(
                mem_dc, 0, 0, w, h, screen_dc, rect.left, rect.top, _SRCCOPY
            )
        else:
            # PW_RENDERFULLCONTENT = 2: needed for Chromium/Electron content.
            ok = u.PrintWindow(hwnd, mem_dc, 2)
        if not ok and method != "screen":
            # Fallback to on-screen blit if PrintWindow is unsupported.
            ok = g.BitBlt(
                mem_dc, 0, 0, w, h, screen_dc, rect.left, rect.top, _SRCCOPY
            )
        if not ok:
            raise CaptureError(f"failed to capture window {hwnd} (err={ctypes.get_last_error()})")

        header = _BITMAPINFOHEADER()
        header.biSize = ctypes.sizeof(_BITMAPINFOHEADER)
        header.biWidth = w
        header.biHeight = -h
        header.biPlanes = 1
        header.biBitCount = 32
        header.biCompression = _BI_RGB
        buf = ctypes.create_string_buffer(w * h * 4)
        got = g.GetDIBits(mem_dc, bitmap, 0, h, buf, ctypes.byref(header), _DIB_RGB_COLORS)
        if got != h:
            raise CaptureError(f"GetDIBits returned {got}/{h} for window {hwnd}")
        return Frame(width=w, height=h, data=bytes(buf))
    finally:
        g.SelectObject(mem_dc, old)
        g.DeleteObject(bitmap)
        g.DeleteDC(mem_dc)
        u.ReleaseDC(0, screen_dc)


def copy_to_clipboard(frame: Frame) -> None:
    """Place a BGRA frame on the Windows clipboard as CF_DIB."""
    _require_windows()
    u = ctypes.WinDLL("user32", use_last_error=True)
    k = ctypes.WinDLL("kernel32", use_last_error=True)

    GMEM_MOVEABLE = 0x0002
    CF_DIB = 8
    header_size = ctypes.sizeof(_BITMAPINFOHEADER)
    # CF_DIB stores bottom-up BGRA; our Frame is top-down, so flip rows.
    row = frame.width * 4
    flipped = bytearray(len(frame.data))
    for y in range(frame.height):
        src = (frame.height - 1 - y) * row
        flipped[y * row : (y + 1) * row] = frame.data[src : src + row]

    header = _BITMAPINFOHEADER()
    header.biSize = header_size
    header.biWidth = frame.width
    header.biHeight = frame.height  # positive => bottom-up for CF_DIB
    header.biPlanes = 1
    header.biBitCount = 32
    header.biCompression = _BI_RGB
    payload = bytes(header) + bytes(flipped)

    k.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
    k.GlobalAlloc.restype = wintypes.HGLOBAL
    k.GlobalLock.argtypes = [wintypes.HGLOBAL]
    k.GlobalLock.restype = ctypes.c_void_p
    k.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
    k.GlobalUnlock.restype = wintypes.BOOL

    u.OpenClipboard.argtypes = [wintypes.HWND]
    u.OpenClipboard.restype = wintypes.BOOL
    u.EmptyClipboard.argtypes = []
    u.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
    u.SetClipboardData.restype = wintypes.HANDLE
    u.CloseClipboard.argtypes = []

    if not u.OpenClipboard(0):
        raise CaptureError(f"OpenClipboard failed (err={ctypes.get_last_error()})")
    try:
        u.EmptyClipboard()
        hmem = k.GlobalAlloc(GMEM_MOVEABLE, len(payload))
        if not hmem:
            raise CaptureError("GlobalAlloc failed")
        ptr = k.GlobalLock(hmem)
        if not ptr:
            k.GlobalFree(hmem)
            raise CaptureError("GlobalLock failed")
        ctypes.memmove(ptr, payload, len(payload))
        k.GlobalUnlock(hmem)
        if not u.SetClipboardData(CF_DIB, hmem):
            k.GlobalFree(hmem)
            raise CaptureError(f"SetClipboardData failed (err={ctypes.get_last_error()})")
    finally:
        u.CloseClipboard()
