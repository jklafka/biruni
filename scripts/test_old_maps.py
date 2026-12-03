#!/usr/bin/env python3
"""Tests for make_old_maps.py on made-up maps (no download). Needs NumPy and
Pillow with WebP; skipped without them."""
import io
import math
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

try:
    import numpy as np
    from PIL import Image, features
    HAVE = features.check("webp")
except ImportError:  # pragma: no cover
    np = None
    HAVE = False

import make_old_maps as mo  # noqa: E402
import tile_pack  # noqa: E402


def made_up_map(west, south, east, north, size=(400, 200), kind="polynomial", order=1, mask=None):
    """A map whose scan corners sit on a lon/lat box (straight in Web
    Mercator, so an affine fit is exact), with control points on a grid."""
    w, h = size
    gcps = []
    x0, y0 = mo.mercator(west, north)
    x1, y1 = mo.mercator(east, south)
    for fx in (0, 0.5, 1):
        for fy in (0, 0.3, 1):
            mx, my = x0 + fx * (x1 - x0), y0 + fy * (y1 - y0)
            lon = math.degrees(mx / mo.R)
            lat = math.degrees(2 * math.atan(math.exp(my / mo.R)) - math.pi / 2)
            gcps.append([fx * w, fy * h, lon, lat])
    return {
        "id": "0123456789abcdef", "allmaps": "https://annotations.allmaps.org/maps/0123456789abcdef@1",
        "manifest": "https://example.org/manifest", "title": "A made-up map", "date": None, "author": None,
        "image": {"service": "https://example.org/iiif/x", "width": w, "height": h},
        "gcps": gcps,
        "resource_mask": mask or [[0, 0], [w, 0], [w, h], [0, h]],
        "geo_mask": [[west, north], [east, north], [east, south], [west, south]],
        "transformation": {"type": kind, "order": order} if kind == "polynomial" else {"type": kind},
    }


def scan(size, left=(200, 30, 30), right=(30, 30, 200)):
    """Left half one color, right half another."""
    w, h = size
    im = Image.new("RGB", size, left)
    im.paste(Image.new("RGB", (w - w // 2, h), right), (w // 2, 0))
    return im


@unittest.skipUnless(HAVE, "needs NumPy and Pillow with WebP")
class Geometry(unittest.TestCase):
    def test_mercator(self):
        x, y = mo.mercator(np.array([0.0, 180.0, -90.0]), np.array([0.0, 0.0, 45.0]))
        self.assertAlmostEqual(x[1], math.pi * mo.R)
        self.assertAlmostEqual(y[0], 0)
        self.assertAlmostEqual(y[2], mo.R * math.log(math.tan(math.pi / 4 + math.pi / 8)), places=3)
        _, yp = mo.mercator(0.0, 90.0)
        self.assertTrue(np.isfinite(yp), "poles are clamped")

    def test_affine_is_exact(self):
        rng = np.random.default_rng(1)
        src = rng.uniform(-2e7, 2e7, (8, 2))
        dst = src @ np.array([[0.001, 0.0002], [-0.0003, -0.001]]) + [5000, 3000]
        t = mo.Transform(src, dst)
        u, v = t(src[:, 0], src[:, 1])
        np.testing.assert_allclose(np.stack([u, v], 1), dst, atol=1e-6)

    def test_higher_orders(self):
        rng = np.random.default_rng(2)
        src = rng.uniform(-1, 1, (20, 2))
        dst = np.stack([src[:, 0] ** 2 + src[:, 1], src[:, 0] * src[:, 1] ** 2], 1)
        u, v = mo.Transform(src, dst, "polynomial", 3)(src[:, 0], src[:, 1])
        np.testing.assert_allclose(np.stack([u, v], 1), dst, atol=1e-9)
        with self.assertRaises(ValueError):
            mo.Transform(src[:5], dst[:5], "polynomial", 2)

    def test_helmert(self):
        a = math.radians(30)
        rot = 2.5 * np.array([[math.cos(a), -math.sin(a)], [math.sin(a), math.cos(a)]])
        src = np.array([[0, 0], [10, 0], [0, 10], [7, 3]], float)
        dst = src @ rot.T + [100, -50]
        u, v = mo.Transform(src, dst, "helmert")(np.array([5.0]), np.array([5.0]))
        np.testing.assert_allclose([u[0], v[0]], rot @ [5, 5] + [100, -50], atol=1e-9)

    def test_thin_plate_spline(self):
        rng = np.random.default_rng(3)
        src = rng.uniform(-3e6, 3e6, (12, 2))
        dst = src * 0.001 + rng.normal(0, 20, (12, 2))  # bent, not affine
        t = mo.Transform(src, dst, "thinPlateSpline")
        u, v = t(src[:, 0], src[:, 1])
        np.testing.assert_allclose(np.stack([u, v], 1), dst, atol=1e-6, err_msg="passes through its points")
        self.assertTrue(np.isfinite(t(np.linspace(-4e6, 4e6, 50), np.zeros(50))[0]).all())
        # Scaling the plane changes nothing (why centring and scaling is safe).
        t2 = mo.Transform(src * 7, dst, "thinPlateSpline")
        q = rng.uniform(-3e6, 3e6, (30, 2))
        np.testing.assert_allclose(t(q[:, 0], q[:, 1]), t2(q[:, 0] * 7, q[:, 1] * 7), atol=1e-6)
        # Affine points give an affine spline.
        flat = src * 0.002 + [10, 20]
        ta = mo.Transform(src, flat, "thinPlateSpline")
        np.testing.assert_allclose(np.stack(ta(q[:, 0], q[:, 1]), 1), q * 0.002 + [10, 20], atol=1e-6)

    def test_bad_points(self):
        with self.assertRaises(ValueError):
            mo.Transform([[0, 0], [1, 1], [2, 2]], [[0, 0], [1, 1], [2, 2]])  # collinear
        with self.assertRaises(ValueError):
            mo.Transform([[0, 0], [1, 0]], [[0, 0], [1, 0]])  # too few
        with self.assertRaises(ValueError):
            mo.Transform([[0, 0], [1, 0], [float("nan"), 1]], [[0, 0], [1, 0], [0, 1]])
        with self.assertRaises(ValueError):
            mo.Transform([[1, 1]] * 4, [[0, 0], [1, 0], [0, 1], [1, 1]], "thinPlateSpline")
        with self.assertRaises(ValueError):
            mo.Transform([[0, 0], [1, 0], [0, 1]], [[0, 0], [1, 0], [0, 1]], "projective")

    def test_tile_texels(self):
        lon, lat = mo.tile_lonlat(0, 0, 0)
        n = tile_pack.TILE_SIZE + 2 * tile_pack.BORDER
        self.assertEqual(lon.shape, (n, n))
        texel = 180 / tile_pack.TILE_SIZE
        self.assertAlmostEqual(lon[0, 1], -180 + texel / 2)
        self.assertAlmostEqual(lon[0, 0], -180 - texel / 2, msg="the border runs past -180")
        self.assertEqual(lat[0, 0], 90, "clamped past the pole")
        self.assertAlmostEqual(lat[-2, 0], -90 + texel / 2)

    def test_tiles_touching(self):
        self.assertEqual(mo.tiles_touching(0, (10, 10, 20, 20)), [(1, 0)])
        # Across the antimeridian: both edges of the level.
        self.assertEqual(sorted(mo.tiles_touching(2, (170, -10, 190, 10))), [(0, 1), (0, 2), (7, 1), (7, 2)])
        self.assertEqual(sorted(mo.tiles_touching(2, (-190, -10, -170, 10))), [(0, 1), (0, 2), (7, 1), (7, 2)])
        self.assertEqual(len(mo.tiles_touching(1, (-274, -111, 221, 104))), 8, "world maps, clamped rows")
        self.assertEqual(mo.tiles_touching(3, (0, 0, 0, 0)), [(8, 4)], "a point still gets a tile")

    def test_point_in_polygon(self):
        ring = [[0, 0], [10, 0], [10, 10], [5, 3], [0, 10]]  # notched
        x = np.array([1, 5, 5, 11, -1])
        y = np.array([1, 2, 6, 5, 5])
        self.assertEqual(list(mo.point_in_polygon(x, y, ring)), [True, True, False, False, False])

    def test_levels(self):
        self.assertEqual(mo.max_level(4.0), mo.MAX_LEVEL)
        self.assertEqual(mo.max_level(0.8), mo.MAX_LEVEL)
        self.assertEqual(mo.max_level(0.79), mo.MAX_LEVEL - 1)
        self.assertEqual(mo.max_level(0.1), 4, "0.1 x 8 = 0.8 still reaches level 4")
        self.assertEqual(mo.max_level(0.09), 3)
        self.assertEqual(mo.max_level(1e-9), mo.MIN_LEVEL)
        m = made_up_map(0, 0, 10, 10, size=(20000, 20000))
        self.assertEqual(mo.download_width(m, 4.0), round(20000 * mo.DOWNLOAD_MARGIN / 4))
        self.assertEqual(mo.download_width(m, 0.9), 10000, "capped at MAX_PIXELS")
        self.assertEqual(mo.download_width(made_up_map(0, 0, 10, 10), 0.9), 400, "never past full size")

    def test_resolution(self):
        # 400 px across 10 degrees each way; a level 7 texel is 360/65536 degrees.
        m = made_up_map(0, -5, 10, 5, size=(400, 400))
        s = mo.scan_pixels_per_texel(m)
        self.assertAlmostEqual(s, 400 / 10 * 360 / 65536, delta=0.01)


@unittest.skipUnless(HAVE, "needs NumPy and Pillow with WebP")
class Warp(unittest.TestCase):
    def texel(self, tiles, z, lon, lat):
        """RGBA of the texel of level z at lon, lat (from the tiles' WebP)."""
        cols, rows = tile_pack.grid(z)
        gx = (lon + 180) / 360 * cols * 256
        gy = (90 - lat) / 180 * rows * 256
        x, y = int(gx // 256), int(gy // 256)
        if (z, x, y) not in tiles:
            return (0, 0, 0, 0)
        im = Image.open(io.BytesIO(tiles[(z, x, y)])).convert("RGBA")
        self.assertEqual(im.size, (258, 258))
        return im.getpixel((int(gx % 256) + 1, int(gy % 256) + 1))

    def test_box(self):
        m = made_up_map(0, -10, 20, 10)
        tiles, top = mo.cut(m, scan((400, 200)), top=4)
        self.assertEqual(top, 4)
        r, g, b, a = self.texel(tiles, 4, 4, 0)
        self.assertGreater(r, 150, "west half red")
        self.assertGreater(a, 250)
        r, g, b, a = self.texel(tiles, 4, 16, 5)
        self.assertGreater(b, 150, "east half blue")
        self.assertEqual(self.texel(tiles, 4, 25, 0)[3], 0, "outside the map")
        self.assertEqual(self.texel(tiles, 4, 10, 15)[3], 0)
        self.assertTrue(all(z <= 4 for z, _, _ in tiles))
        self.assertIn((0, 1, 0), tiles, "coarse levels too")
        data = tile_pack.write(mo.MIN_LEVEL, top, tiles)
        self.assertEqual(tile_pack.check(data)["present"], len(tiles))

    def test_mask(self):
        # Only the scan's left half is the map.
        m = made_up_map(0, -10, 20, 10, mask=[[0, 0], [200, 0], [200, 200], [0, 200]])
        tiles, _ = mo.cut(m, scan((400, 200)), top=4)
        self.assertGreater(self.texel(tiles, 4, 4, 0)[3], 250)
        self.assertEqual(self.texel(tiles, 4, 16, 0)[3], 0, "masked out")

    def test_antimeridian(self):
        m = made_up_map(170, -10, 190, 10)
        tiles, _ = mo.cut(m, scan((400, 200)), top=4)
        self.assertGreater(self.texel(tiles, 4, 174, 0)[0], 150, "west of the line: red")
        self.assertGreater(self.texel(tiles, 4, -174, 0)[2], 150, "east of the line: blue, at -174")
        self.assertEqual(self.texel(tiles, 4, -160, 0)[3], 0)

    def test_thin_plate_and_helmert_maps(self):
        for kind in ("thinPlateSpline", "helmert"):
            m = made_up_map(0, -10, 20, 10, kind=kind)
            tiles, _ = mo.cut(m, scan((400, 200)), top=3)
            self.assertGreater(self.texel(tiles, 3, 4, 0)[0], 150, kind)
            self.assertEqual(self.texel(tiles, 3, 30, 0)[3], 0, kind)


@unittest.skipUnless(HAVE, "needs NumPy and Pillow with WebP")
class Sources(unittest.TestCase):
    ANNOTATION = {
        "id": "https://annotations.allmaps.org/maps/aff918ea5d666cf5", "type": "GeoreferencedMap",
        "resource": {
            "id": "https://www.davidrumsey.com/luna/servlet/iiif/RUMSEY~8~1~1~2", "type": "ImageService2",
            "width": 1000, "height": 800,
            "partOf": [{"type": "Canvas", "id": "c", "label": {"none": ["A  Newe Mape\nof Tartary."]},
                        "partOf": [{"type": "Manifest", "id": "https://example.org/m/manifest"}]}]},
        "gcps": [{"resource": [1, 2], "geo": [30.5, 50.25]}, {"resource": [900, 2], "geo": [90, 50]},
                 {"resource": [1, 700], "geo": [30, 10]}],
        "resourceMask": [[0, 0], [1000, 0], [1000, 800], [0, 800]],
        "geoMask": {"type": "Polygon", "coordinates": [[[30, 50], [90, 50], [90, 10], [30, 10], [30, 50]]]},
        "transformation": {"type": "polynomial", "options": {"order": 1}},
        "_allmaps": {"version": "https://annotations.allmaps.org/maps/aff918ea5d666cf5@abc"},
    }

    def test_from_annotation(self):
        m = mo.from_annotation(self.ANNOTATION)
        self.assertEqual(m["id"], "aff918ea5d666cf5")
        self.assertEqual(m["title"], "A Newe Mape of Tartary.")
        self.assertEqual(m["manifest"], "https://example.org/m/manifest")
        self.assertEqual(m["gcps"][0], [1, 2, 30.5, 50.25])
        self.assertEqual(len(m["geo_mask"]), 4, "closing point dropped")
        self.assertEqual(m["transformation"], {"type": "polynomial", "order": 1})
        self.assertIsNone(m["date"])
        self.assertEqual(mo.mask_bounds(m), (30, 10, 90, 50))
        self.assertEqual(mo.image_url(m, 512),
                         "https://www.davidrumsey.com/luna/servlet/iiif/RUMSEY~8~1~1~2/full/512,/0/default.jpg")
        tps = dict(self.ANNOTATION, transformation={"type": "thinPlateSpline"})
        self.assertEqual(mo.from_annotation(tps)["transformation"], {"type": "thinPlateSpline"})

    def test_catalog_entry(self):
        m = made_up_map(0, -10, 20, 10)
        e = mo.catalog_entry(m, "oldmap-0123456789abcdef.0011223344556677.tiles", b"pack", 5)
        self.assertEqual(e["url"], mo.BASE_URL + "/files/oldmap-0123456789abcdef.0011223344556677.tiles")
        self.assertEqual(e["bounds"], [0, -10, 20, 10])
        self.assertEqual((e["min_level"], e["max_level"], e["size"]), (0, 5, 4))
        self.assertEqual(e["license"], "CC BY-NC-SA 3.0")
        # A border extrapolated past the pole is clamped.
        world = made_up_map(-185, -53, 140, 80)
        world["geo_mask"][0][1] = 103
        self.assertEqual(mo.catalog_entry(world, "x", b"", 3)["bounds"], [-185, -53, 140, 90])

    def test_build_keep_going(self):
        import json
        import tempfile
        from unittest import mock

        good, bad = made_up_map(0, -10, 20, 10), made_up_map(30, -10, 50, 10)
        bad["id"] = "fedcba9876543210"

        def fake_pack(m, top=None):
            if m["id"] == bad["id"]:
                raise OSError("HTTP Error 503: Service Unavailable")
            return b"pack", 3
        with tempfile.TemporaryDirectory() as d:
            src, cat = os.path.join(d, "maps.json"), os.path.join(d, "catalog.json")
            with open(src, "wb") as f:
                f.write(mo.sources_text({"maps": [good, bad]}).encode())
            with mock.patch.object(mo, "pack", fake_pack), mock.patch.object(mo, "CACHE", d), \
                    mock.patch("sys.stdout", io.StringIO()), mock.patch("sys.stderr", io.StringIO()):
                with self.assertRaises(OSError):
                    mo.build([], cat, path=src)
                self.assertEqual(mo.build([], cat, path=src, keep_going=True), [bad["id"]])
            with open(cat, "rb") as f:
                self.assertEqual([e["id"] for e in json.load(f)["maps"]], [good["id"]])

    def test_pin_failure_leaves_no_placeholder(self):
        import json
        import tempfile
        from unittest import mock

        import data_sources
        with tempfile.TemporaryDirectory() as d:
            src, lock = os.path.join(d, "maps.json"), os.path.join(d, "lock.json")
            with open(src, "wb") as f:
                f.write(mo.sources_text({"maps": [made_up_map(0, -10, 20, 10)]}).encode())
            with open(lock, "wb") as f:
                f.write(data_sources.dump_lock({"version": 1, "sources": []}))

            def broken(*a, **k):
                raise OSError("HTTP Error 400")
            with mock.patch.object(data_sources, "bump", broken), \
                    mock.patch("sys.stderr", io.StringIO()), self.assertRaises(SystemExit) as e:
                mo.pin([], path=src, lock=lock)
            self.assertIn("0123456789abcdef", str(e.exception.code))
            with open(lock, "rb") as f:
                self.assertEqual(json.load(f)["sources"], [])


if __name__ == "__main__":
    unittest.main()
