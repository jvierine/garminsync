import tempfile
import unittest
from pathlib import Path

from build import kml
from tracks import degrees, grid


class Grid(unittest.TestCase):
    def test_origin(self):
        self.assertEqual(grid(0, 0), (65536, 65536))

    def test_roundtrip(self):
        for lat, lon in [(69.67, 18.92), (-70, -124), (35, 135)]:
            a, b = degrees(*grid(lat, lon))
            self.assertAlmostEqual(a, lat)
            self.assertAlmostEqual(b, lon)

    def test_parent(self):
        for i in range(8):
            for j in range(8):
                x, y = grid(*degrees(72240 + i + 0.5, 29608 + j + 0.5))
                self.assertEqual((int(x) // 8, int(y) // 8), (9030, 3701))

    def test_kml(self):
        points = [
            degrees(72240 + x, 29608 + y)
            for x, y in [(0, 0), (1, 0), (1, 1), (0, 1), (0, 0)]
        ]
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "history.kml"
            p.write_text(
                '<kml xmlns="http://www.opengis.net/kml/2.2"><Polygon><outerBoundaryIs><LinearRing><coordinates>'
                + " ".join(f"{lon},{lat},0" for lat, lon in points)
                + "</coordinates></LinearRing></outerBoundaryIs></Polygon></kml>"
            )
            self.assertEqual(kml(p), {(72240, 29608)})

    def test_latest_three_before_merging_areas(self):
        import json
        import sqlite3

        from build import centers

        with tempfile.TemporaryDirectory() as d:
            state = Path(d)
            db = sqlite3.connect(state / "tracks.sqlite")
            db.execute("create table tracks(payload text)")
            for t, lon in [(1, 10), (2, 20), (3, 30), (3, 30), (4, 20)]:
                db.execute(
                    "insert into tracks values(?)", (json.dumps([[t, 60, lon], []]),)
                )
            db.commit()
            db.close()
            areas, position = centers(state, None)
            self.assertEqual(position, grid(60, 20))
            self.assertEqual(
                [x + 6 for x, y in areas],
                [int(grid(60, lng)[0] / 8) for lng in (20, 30)],
            )
