"""Terrain classification and watch representation, without network access."""

import base64
import unittest
from unittest.mock import patch
import numpy as np
import terrain


class Terrain(unittest.TestCase):
    def test_contours(self):
        # One metre per sample. Adjacent tiles must agree at the shared edge.
        z = np.broadcast_to(np.arange(770) - 0.5, (770, 770))
        lines = dict(terrain.contours(z))
        for tile in [0, 12]:
            level, n, *points = lines[tile]
            self.assertEqual((level, n), (1, 2))
            self.assertEqual(set(points[::2]), {round(50 * 255 / 64)})
            self.assertEqual(set(points[1::2]), {0, 255})
        self.assertEqual(lines[1][0], 2)
        self.assertFalse(any(data for _, data in terrain.contours(np.zeros_like(z))))

    def test_grade(self):
        # Web Mercator zoom 12, centred on the equator.
        metres = 40075016.68557849 / 1048576
        for angle, code in [(0, 0), (26, 1), (31, 2), (36, 3), (42, 4), (55, 5)]:
            z = np.broadcast_to(
                np.arange(770) * metres * np.tan(np.radians(angle)), (770, 770)
            )
            self.assertTrue((terrain.slope(z, 65488) == code).all())

    def test_packet_roundtrip(self):
        a = np.random.default_rng(123).integers(0, 9, size=(64, 64), dtype=np.uint8)
        a[1, :] = 0
        data = terrain.pack(a)
        self.assertLess(len(data), 6000)
        flat = []
        for b in base64.b64decode(data):
            n = b % 16 + 1
            self.assertLessEqual(len(flat) % 64 + n, 64)
            flat.extend([b // 16] * n)
        self.assertEqual(flat, a.flatten().tolist())

    def test_vectors(self):
        rng = np.random.default_rng(27)
        for a in [
            np.zeros((32, 32), dtype=np.uint8),
            np.full((32, 32), 8, dtype=np.uint8),
            rng.integers(0, 9, size=(32, 32), dtype=np.uint8),
        ]:
            packed = terrain.pack_vectors(a)
            self.assertLessEqual(len(packed), 4096)
            restored = np.zeros_like(a)
            buf = base64.b64decode(packed)
            for start in range(0, len(buf), 3):
                r = int.from_bytes(buf[start : start + 3], "little")
                x, y, w, h, c = (
                    r % 32,
                    (r // 32) % 32,
                    (r // 1024) % 32 + 1,
                    (r // 32768) % 32 + 1,
                    r // 1048576,
                )
                restored[y : y + h, x : x + w] = c
            np.testing.assert_array_equal(restored, a)
        self.assertEqual(len(list(terrain.rectangles(np.ones((32, 32))))), 1)

    def test_nve_palette(self):
        a = np.zeros((768, 768, 4), dtype=np.int32)
        for i, c in enumerate(terrain.COLORS[1:], 1):
            a[0, i] = [c >> 16, (c >> 8) & 255, c & 255, 255]
        with patch.object(terrain, "image", return_value=a):
            self.assertEqual(terrain.nve(0, 0)[0, :9].tolist(), list(range(9)))
            a[1, 1] = [1, 2, 3, 255]
            with self.assertRaises(ValueError):
                terrain.nve(0, 0)


if __name__ == "__main__":
    unittest.main()
