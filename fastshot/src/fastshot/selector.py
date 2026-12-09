"""Interactive drag-to-select region overlay (tkinter, standard library only).

A transparent full-screen window is placed over the virtual desktop. The user
drags a rectangle; on release the rectangle is returned in virtual-desktop
coordinates, ready to hand to ``capture_region``. Press Esc to cancel.
"""
from __future__ import annotations

import ctypes
from dataclasses import dataclass

from .capture import CaptureError, IS_WINDOWS, screen_info


@dataclass(frozen=True)
class Selection:
    x: int
    y: int
    width: int
    height: int

    @property
    def cancelled(self) -> bool:
        return self.width <= 0 or self.height <= 0


def _win_overlay_flags(root) -> None:
    """Make the overlay borderless, always-on-top, and click-through-safe."""
    root.overrideredirect(True)
    root.attributes("-topmost", True)
    try:
        # WS_EX_LAYERED | WS_EX_TRANSPARENT not needed; alpha handles visuals.
        root.attributes("-alpha", 0.35)
    except Exception:
        pass
    if IS_WINDOWS:
        try:
            user32 = ctypes.WinDLL("user32")
            hwnd = int(root.frame(), 16)
            GWL_EXSTYLE = -20
            WS_EX_LAYERED = 0x00080000
            WS_EX_TOOLWINDOW = 0x00000080
            style = user32.GetWindowLongW(hwnd, GWL_EXSTYLE)
            user32.SetWindowLongW(
                hwnd, GWL_EXSTYLE,
                style | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            )
        except Exception:
            pass  # cosmetic only; selection still works


def select_region() -> Selection:
    """Block until the user drags a region or cancels. Returns a Selection."""
    try:
        import tkinter as tk
    except ImportError as exc:
        raise CaptureError(f"tkinter is required for interactive selection: {exc}")

    if not IS_WINDOWS:
        raise CaptureError("interactive selector is Windows-only in this build")

    info = screen_info()
    vx, vy = info["virtual_x"], info["virtual_y"]
    vw, vh = info["virtual_width"], info["virtual_height"]
    if vw <= 0 or vh <= 0:
        raise CaptureError("invalid virtual desktop geometry")

    root = tk.Tk()
    _win_overlay_flags(root)
    # Cover the whole virtual desktop. On negative-origin multi-monitor setups
    # tkinter geometry accepts the negative offsets after the '+' separators.
    root.geometry(f"{vw}x{vh}+{vx}+{vy}")
    canvas = tk.Canvas(root, cursor="cross", highlightthickness=0, bd=0)
    canvas.pack(fill="both", expand=True)

    state = {"start": None, "rect_id": None, "result": Selection(0, 0, 0, 0)}

    def on_press(event):
        state["start"] = (event.x_root, event.y_root)

    def _draw(x0, y0, x1, y1):
        # Convert screen coords -> overlay-local coords.
        lx0, ly0 = x0 - vx, y0 - vy
        lx1, ly1 = x1 - vx, y1 - vy
        if state["rect_id"] is None:
            state["rect_id"] = canvas.create_rectangle(
                lx0, ly0, lx1, ly1,
                outline="#00e5ff", width=2, fill="#00e5ff", stipple="gray25",
            )
        else:
            canvas.coords(state["rect_id"], lx0, ly0, lx1, ly1)

    def on_drag(event):
        if state["start"] is None:
            return
        _draw(state["start"][0], state["start"][1], event.x_root, event.y_root)

    def finish(event):
        if state["start"] is None:
            return
        sx, sy = state["start"]
        ex, ey = event.x_root, event.y_root
        x = min(sx, ex)
        y = min(sy, ey)
        w = abs(ex - sx)
        h = abs(ey - sy)
        state["result"] = Selection(x, y, w, h)
        root.quit()

    def on_cancel(_event=None):
        state["result"] = Selection(0, 0, 0, 0)
        root.quit()

    canvas.bind("<ButtonPress-1>", on_press)
    canvas.bind("<B1-Motion>", on_drag)
    canvas.bind("<ButtonRelease-1>", finish)
    root.bind("<Escape>", on_cancel)
    root.bind("<q>", on_cancel)
    root.protocol("WM_DELETE_WINDOW", on_cancel)

    # Grab so we receive mouse events even over other windows.
    try:
        canvas.grab_set()
    except Exception:
        pass
    root.focus_force()
    root.mainloop()
    result = state["result"]
    root.destroy()
    return result
