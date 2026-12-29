import tempfile
import unittest
from pathlib import Path

from history import snapshot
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
            self.assertEqual(snapshot(p), ({(72240, 29608)}, {(9030, 3701)}))

    def test_latest_ten_before_merging_areas(self):
        import json
        import sqlite3

        from build import centers

        with tempfile.TemporaryDirectory() as d:
            state = Path(d)
            db = sqlite3.connect(state / "tracks.sqlite")
            db.execute("create table tracks(payload text)")
            for t, lon in [(1, 10), (2, 20), (3, 30), (3, 30)] + [
                (t, 20) for t in range(4, 12)
            ]:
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

    def test_shared_vector_geometry(self):
        from maps import vector_tiles

        tiles = list(vector_tiles([[([(10, 0), (10, 40), (10, 320)], "#6bc6ae", 2)]]))
        self.assertEqual(len(tiles), 144)
        self.assertEqual(
            tiles[0], bytes([0, 0, 0, 6, 8, 2, 10, 0, 10, 255, 0, 0, 0, 0])
        )
        self.assertEqual(
            tiles[12], bytes([0, 0, 0, 0, 0, 6, 8, 2, 10, 0, 10, 64, 0, 0])
        )
        self.assertEqual(tiles[1], b"")


class History(unittest.TestCase):
    def test_mixed_layers_and_holes(self):
        import json
        import sqlite3

        from history import FIT_EPOCH, configure, coverage
        from tracks import N, index

        def ring(x, y, n):
            coords = [
                degrees(x + i, y + j)
                for i, j in [(0, 0), (0, n), (n, n), (n, 0), (0, 0)]
            ]
            return (
                "<LinearRing><coordinates>"
                + " ".join(f"{lon},{lat}" for lat, lon in coords)
                + "</coordinates></LinearRing>"
            )

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            file = root / "sample.kml"
            file.write_text(f"""<kml><Document>
            <Placemark><name>squadrats</name><Polygon><outerBoundaryIs>{ring(72000, 29600, 8)}</outerBoundaryIs></Polygon></Placemark>
            <Placemark><name>squadratinhos</name><ExtendedData><Data name="size"><value>8</value></Data></ExtendedData>
            <MultiGeometry><Polygon><outerBoundaryIs>{ring(72000, 29600, 3)}</outerBoundaryIs>
            <innerBoundaryIs>{ring(72001, 29601, 1)}</innerBoundaryIs></Polygon></MultiGeometry></Placemark>
            <Placemark><name>yard</name><Polygon><outerBoundaryIs>{ring(71992, 29600, 8)}</outerBoundaryIs></Polygon></Placemark>
            </Document></kml>""")
            config = {"center": [60, 20]}
            configure(root, config, ["combined", str(file)])
            file.unlink()
            cutoff = int(config["kml_timestamp"] - FIT_EPOCH)
            db = sqlite3.connect(root / "tracks.sqlite")
            db.execute(
                "create table tracks(path text,size integer,mtime integer,payload text)"
            )
            for dt, x in [(-1, 71000), (0, 71001), (1, 73000)]:
                db.execute(
                    "insert into tracks values(?,1,1,?)",
                    (str(dt), json.dumps([[cutoff + dt, 60, 20], [x * N + 29600]])),
                )
            db.commit()
            db.close()
            recent = set()
            _, all_cells = index(root, root, after=cutoff, recent=recent)
            self.assertEqual(recent, {(73000, 29600)})
            for source, total in [("combined", 9), ("kml", 8), ("garmin", 3)]:
                configure(root, config, [source])
                cells, big = coverage(config, all_cells, recent)
                self.assertEqual(len(cells), total)
                self.assertNotIn((72001, 29601), cells)
                if source == "combined":
                    self.assertEqual(big, {(9000, 3700), (9125, 3700)})
            before = (root / "settings.json").read_bytes()
            file.write_text("<kml/>")
            with self.assertRaises(ValueError):
                configure(root, config, ["combined", str(file)])
            self.assertEqual((root / "settings.json").read_bytes(), before)
