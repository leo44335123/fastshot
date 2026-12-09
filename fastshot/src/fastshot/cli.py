"""fastshot -- a fast, zero-dependency Windows screenshot CLI.

Commands:
    screen       capture primary screen or the whole virtual desktop
    region       capture an explicit rectangle (x y w h)
    select       drag-to-select a region with the mouse
    window       capture a visible window (active one, or --title match)
    windows      list visible windows with titles
    info         print screen/monitor geometry (no capture)
    bench        synthetic PNG-encode benchmark
    version      print version

See ``fastshot <cmd> --help`` for per-command options.
"""
from __future__ import annotations

import argparse
import sys
import time
from datetime import datetime
from pathlib import Path

# Support BOTH `python -m fastshot.cli` and `python src/fastshot/cli.py`.
# In the latter case there is no package context, so make `src` importable and
# use absolute imports throughout this module.
if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from fastshot import __version__
from fastshot.capture import (
    CaptureError,
    capture_region,
    capture_screen,
    capture_window,
    copy_to_clipboard,
    enable_dpi_awareness,
    find_window,
    list_windows,
    screen_info,
)


def _default_path(prefix: str = "fastshot") -> str:
    return f"{prefix}_{datetime.now().strftime('%Y%m%d_%H%M%S')}.png"


def _finish(frame, args) -> int:
    """Common post-capture step: clipboard and/or PNG file output."""
    did_output = False

    if getattr(args, "clipboard", False):
        copy_to_clipboard(frame)
        print("clipboard=ok (CF_DIB)")
        did_output = True

    path = getattr(args, "output", None) or _default_path()
    target = Path(path).expanduser()
    if str(target.parent):
        target.parent.mkdir(parents=True, exist_ok=True)
    png = frame.to_png(compress_level=args.compress, alpha=args.alpha)
    target.write_bytes(png)
    print(f"file={target.resolve()}")
    print(f"size={frame.width}x{frame.height} bytes={len(png)}")
    did_output = True
    return 0 if did_output else 1


def add_common(p: argparse.ArgumentParser) -> None:
    p.add_argument("-o", "--output",
                   help="output PNG path (default: fastshot_<timestamp>.png)")
    p.add_argument("--clipboard", action="store_true",
                   help="also copy the image to the clipboard (CF_DIB)")
    p.add_argument("--alpha", action="store_true",
                   help="write an RGBA PNG with an opaque alpha channel")
    p.add_argument("--compress", type=int, default=6, choices=range(0, 10),
                   metavar="0-9",
                   help="zlib compression level 0-9 (default 6; 1 is faster)")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="fastshot",
        description="Fast, dependency-free Windows screenshot tool.",
    )
    sub = parser.add_subparsers(dest="command")

    p = sub.add_parser("screen", help="capture primary screen or all monitors")
    p.add_argument("--all-monitors", action="store_true",
                   help="capture the whole virtual desktop across monitors")
    add_common(p)

    p = sub.add_parser("region", help="capture a rectangle: x y w h")
    for name in ("x", "y", "w", "h"):
        p.add_argument(name, type=int)
    add_common(p)

    p = sub.add_parser("select", help="drag-to-select a region with the mouse")
    add_common(p)

    p = sub.add_parser("window", help="capture a visible window")
    p.add_argument("--title", help="window-title substring (case-insensitive)")
    p.add_argument("--method", choices=("printwindow", "screen"),
                   default="printwindow",
                   help="printwindow (default, can grab background) or on-screen blit")
    add_common(p)

    p = sub.add_parser("windows", help="list visible titled windows")
    p.add_argument("--json", action="store_true", help="emit JSON lines")

    sub.add_parser("info", help="print screen/monitor geometry")

    p = sub.add_parser("bench", help="benchmark synthetic PNG encoding")
    p.add_argument("-n", "--iterations", type=int, default=5)

    sub.add_parser("version", help="print version")
    return parser


def _bench_png() -> dict:
    from .png import encode_png

    w, h = 1920, 1080
    row = bytes((i * 7) % 256 for i in range(w * 3))
    pixels = row * h
    t0 = time.perf_counter()
    out = encode_png(w, h, pixels, compress_level=1)
    dt = time.perf_counter() - t0
    return {"w": w, "h": h, "seconds": round(dt, 4), "bytes": len(out)}


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if not args.command:
        parser.print_help()
        return 0

    if args.command == "version":
        print(__version__)
        return 0
    if args.command == "bench":
        results = [_bench_png() for _ in range(max(1, args.iterations))]
        best = min(results, key=lambda r: r["seconds"])
        print(f"png_encode {best['w']}x{best['h']}: {best['seconds']}s "
              f"best of {len(results)} (out={best['bytes']} bytes)")
        return 0

    # DPI awareness must be enabled before any GDI geometry/capture call.
    enable_dpi_awareness()

    try:
        if args.command == "info":
            info = screen_info()
            print(f"primary         : {info['primary_width']}x{info['primary_height']}")
            print(f"virtual desktop : x={info['virtual_x']} y={info['virtual_y']} "
                  f"{info['virtual_width']}x{info['virtual_height']}")
            print(f"monitors        : {info['monitors']}")
            return 0

        if args.command == "windows":
            wins = list_windows()
            if not wins:
                print("(no visible titled windows)")
                return 0
            if args.json:
                import json
                for w in wins:
                    print(json.dumps(w, ensure_ascii=False))
            else:
                print(f"{'HWND':>12}  {'WxH':>11}  TITLE")
                for w in wins:
                    print(f"{w['hwnd']:>12}  {w['width']:>4}x{w['height']:<6}  {w['title']}")
            return 0

        if args.command == "screen":
            return _finish(capture_screen(all_monitors=args.all_monitors), args)

        if args.command == "region":
            if args.w <= 0 or args.h <= 0:
                raise CaptureError("width and height must be positive")
            return _finish(capture_region(args.x, args.y, args.w, args.h), args)

        if args.command == "select":
            from fastshot.selector import select_region
            sel = select_region()
            if sel.cancelled:
                print("cancelled")
                return 130
            return _finish(capture_region(sel.x, sel.y, sel.width, sel.height), args)

        if args.command == "window":
            if args.title:
                target = find_window(args.title)
            else:
                wins = list_windows()
                if not wins:
                    raise CaptureError("no visible titled window available")
                target = wins[0]
            return _finish(
                capture_window(target["hwnd"], method=args.method), args
            )
    except CaptureError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    parser.error(f"unknown command: {args.command}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
