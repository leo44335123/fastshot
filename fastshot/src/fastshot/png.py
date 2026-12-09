"""Dependency-free PNG encoder.

Only the standard library is used: ``struct`` for chunks and ``zlib`` for
DEFLATE. This keeps ``fastshot`` install-free and fast to start -- no Pillow,
no numpy, no import-time native extension loading.

The encoder writes 8-bit RGB or RGBA PNGs with filter type 0 (None) on every
scanline. For screenshots this is an excellent trade-off: DEFLATE already
compresses the unfiltered rows very well, and skipping per-row filters keeps
encoding single-pass and predictable.
"""
from __future__ import annotations

import struct
import zlib

_PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def _chunk(tag: bytes, payload: bytes) -> bytes:
    """Build one PNG chunk: length + type + payload + CRC32(type+payload)."""
    return (
        struct.pack(">I", len(payload))
        + tag
        + payload
        + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)
    )


def encode_png(
    width: int,
    height: int,
    pixels: bytes | bytearray | memoryview,
    *,
    has_alpha: bool = False,
    compress_level: int = 6,
) -> bytes:
    """Encode interleaved, top-down RGB(A) bytes into a complete PNG file.

    Args:
        width, height: image dimensions in pixels.
        pixels: row-major buffer; each row is ``width * channels`` bytes with
            channel order RGB, or RGBA when ``has_alpha`` is True.
        has_alpha: select color type 6 (RGBA) instead of 2 (RGB).
        compress_level: zlib level 0..9. 1 is measurably faster with only a
            small size penalty for screenshots; 6 is the balanced default.

    Returns:
        A ``bytes`` object containing the full PNG stream.

    Raises:
        ValueError: if dimensions are invalid or the buffer has the wrong size.
    """
    if width <= 0 or height <= 0:
        raise ValueError(f"invalid dimensions: {width}x{height}")

    channels = 4 if has_alpha else 3
    expected = width * height * channels
    data = memoryview(pixels).cast("B")
    if len(data) != expected:
        raise ValueError(
            f"pixel buffer size mismatch: got {len(data)}, expected {expected} "
            f"({width}x{height}x{channels})"
        )

    stride = width * channels
    # One filter byte (0 = None) in front of every scanline.
    raw = bytearray((stride + 1) * height)
    for y in range(height):
        src_start = y * stride
        dst_start = y * (stride + 1)
        raw[dst_start + 1 : dst_start + stride + 1] = data[
            src_start : src_start + stride
        ]

    color_type = 6 if has_alpha else 2
    ihdr = struct.pack(
        ">IIBBBBB",
        width,
        height,
        8,  # bit depth
        color_type,
        0,  # compression method
        0,  # filter method
        0,  # interlace
    )

    if not 0 <= compress_level <= 9:
        raise ValueError("compress_level must be between 0 and 9")
    compressor = zlib.compressobj(compress_level, zlib.DEFLATED, 15)
    idat = compressor.compress(bytes(raw)) + compressor.flush()

    return (
        _PNG_SIGNATURE
        + _chunk(b"IHDR", ihdr)
        + _chunk(b"IDAT", idat)
        + _chunk(b"IEND", b"")
    )
