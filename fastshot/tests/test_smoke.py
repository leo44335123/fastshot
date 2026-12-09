"""Unit tests: pytest-compatible and stdlib-unittest compatible.

All tests are platform-independent (no real screen capture) so they run
headless in CI. Real capture is verified by the CLI acceptance commands.
"""
import struct
import sys
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from fastshot.cli import build_parser  # noqa: E402
from fastshot.capture import Frame  # noqa: E402
from fastshot.png import encode_png  # noqa: E402

PNG_SIG = b"\x89PNG\r\n\x1a\n"


def parse_chunks(data: bytes):
    assert data[:8] == PNG_SIG
    pos = 8
    chunks = []
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        tag = data[pos + 4:pos + 8]
        payload = data[pos + 8:pos + 8 + length]
        (crc,) = struct.unpack(">I", data[pos + 8 + length:pos + 12 + length])
        assert crc == zlib.crc32(tag + payload) & 0xFFFFFFFF
        chunks.append((tag, payload))
        pos += 12 + length
    return chunks


class TestPng(unittest.TestCase):
    def test_signature_and_chunks(self):
        out = encode_png(2, 1, bytes([255, 0, 0, 0, 255, 0]))
        self.assertTrue(out.startswith(PNG_SIG))
        chunks = parse_chunks(out)
        tags = [c[0] for c in chunks]
        self.assertEqual(tags, [b"IHDR", b"IDAT", b"IEND"])

    def test_ihdr_fields_rgb(self):
        out = encode_png(3, 2, bytes(3 * 2 * 3))
        _, ihdr = parse_chunks(out)[0]
        w, h, depth, ctype, comp, filt, inter = struct.unpack(">IIBBBBB", ihdr)
        self.assertEqual((w, h, depth, ctype, comp, filt, inter),
                         (3, 2, 8, 2, 0, 0, 0))

    def test_ihdr_fields_rgba(self):
        out = encode_png(1, 1, bytes([0, 0, 0, 255]), has_alpha=True)
        _, ihdr = parse_chunks(out)[0]
        self.assertEqual(struct.unpack(">IIBBBBB", ihdr)[3], 6)

    def test_pixel_roundtrip_via_zlib(self):
        pixels = bytes([10, 20, 30, 40, 50, 60])  # 2x1 RGB
        out = encode_png(2, 1, pixels, compress_level=0)
        idat = dict(parse_chunks(out))[b"IDAT"]
        raw = zlib.decompress(idat)
        # filter byte 0 prepended to the single scanline
        self.assertEqual(raw, b"\x00" + pixels)

    def test_bad_buffer_size_raises(self):
        with self.assertRaises(ValueError):
            encode_png(2, 2, bytes(3))  # needs 12 bytes

    def test_filter_byte_per_row(self):
        out = encode_png(1, 3, bytes(9), compress_level=0)
        raw = zlib.decompress(dict(parse_chunks(out))[b"IDAT"])
        self.assertEqual(len(raw), 3 * (1 + 3))
        self.assertEqual([raw[i * 4] for i in range(3)], [0, 0, 0])


class TestFrame(unittest.TestCase):
    def test_bgra_to_rgb(self):
        # 1x2 BGRA: pixel1=(B=1,G=2,R=3,A=255), pixel2=(B=4,G=5,R=6,A=255)
        frame = Frame(1, 2, bytes([1, 2, 3, 255, 4, 5, 6, 255]))
        self.assertEqual(frame.to_rgb(), bytes([3, 2, 1, 6, 5, 4]))

    def test_bgra_to_rgba(self):
        frame = Frame(1, 1, bytes([10, 20, 30, 40]))
        self.assertEqual(frame.to_rgba(), bytes([30, 20, 10, 40]))

    def test_to_png_valid(self):
        frame = Frame(1, 1, bytes([0, 0, 255, 255]))  # pure red in BGRA
        out = frame.to_png(compress_level=0)
        self.assertTrue(out.startswith(PNG_SIG))
        raw = zlib.decompress(dict(parse_chunks(out))[b"IDAT"])
        self.assertEqual(raw, b"\x00" + bytes([255, 0, 0]))

    def test_bad_size_raises(self):
        with self.assertRaises(ValueError):
            Frame(2, 2, bytes(4))


class TestCli(unittest.TestCase):
    def test_parser_commands(self):
        parser = build_parser()
        for argv in (["screen"], ["region", "0", "0", "10", "10"],
                     ["select"], ["window"], ["windows"], ["info"], ["bench"]):
            args = parser.parse_args(argv)
            self.assertEqual(args.command, argv[0])

    def test_region_ints(self):
        args = build_parser().parse_args(["region", "1", "2", "3", "4"])
        self.assertEqual((args.x, args.y, args.w, args.h), (1, 2, 3, 4))

    def test_compress_choice(self):
        args = build_parser().parse_args(["screen", "--compress", "0"])
        self.assertEqual(args.compress, 0)


if __name__ == "__main__":
    unittest.main()
