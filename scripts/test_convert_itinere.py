#!/usr/bin/env python3
"""Tests for convert_itinere.py on made-up features (no download)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_itinere as ci  # noqa: E402
import hist_format as hf  # noqa: E402


def feature(name, lonlats, typ="Main Road", status="Conjectured", lower=9999.0, upper=9999.0, multi=True):
    coords = [list(ci.project(lon, lat)) for lon, lat in lonlats]
    geom = {"type": "MultiLineString", "coordinates": [coords]} if multi else {"type": "LineString", "coordinates": coords}
    return {"type": "Feature", "geometry": geom,
            "properties": {"Name": name, "Type": typ, "Segment_s": status,
                           "Lower_Date": lower, "Upper_Date": upper}}


def collection(*features):
    return {"type": "FeatureCollection", "crs": {"type": "name", "properties": {"name": ci.CRS}},
            "features": list(features)}


class ConvertItinere(unittest.TestCase):
    def test_mercator_round_trip(self):
        for lon, lat in [(0, 0), (12.4964, 41.9028), (-9.4, 38.7), (44.4, 33.3), (-3.2, 55.95), (179.9, -84), (-180, 84)]:
            x, y = ci.project(lon, lat)
            back = ci.unproject(x, y)
            self.assertAlmostEqual(back[0], lon, places=9)
            self.assertAlmostEqual(back[1], lat, places=9)
        # Ellipsoidal, not spherical: 45 N is 5,591,295.9 m north (EPSG:3395).
        self.assertAlmostEqual(ci.project(0, 45)[1], 5591295.9185, places=2)

    def test_years_and_tags(self):
        self.assertEqual(ci.span({"Lower_Date": 9999.0, "Upper_Date": 9999.0}), (ci.DEFAULT_FROM, ci.DEFAULT_TO))
        self.assertEqual(ci.span({"Lower_Date": -200.0, "Upper_Date": 9999.0}), (-200, ci.DEFAULT_TO))
        self.assertEqual(ci.span({"Lower_Date": 9999.0, "Upper_Date": 250.0}), (ci.DEFAULT_FROM, 250))
        self.assertEqual(ci.span({"Lower_Date": 513.0, "Upper_Date": 9999.0}), (513, 513), "later than the default end")
        self.assertEqual(ci.span({"Lower_Date": 0.0, "Upper_Date": 9999.0})[0], 1, "no year 0")
        self.assertEqual(ci.span({"Lower_Date": 300.0, "Upper_Date": 100.0}), (100, 300))
        self.assertEqual(ci.span({}), (ci.DEFAULT_FROM, ci.DEFAULT_TO))
        self.assertEqual(ci.tag({"Type": "Main Road"}), ci.MAIN)
        self.assertEqual(ci.tag({"Type": "Secondary Road"}), ci.SECONDARY)
        self.assertEqual(ci.tag({"Type": "Main Road", "Segment_s": "Hypothetical"}), ci.HYPOTHETICAL)

    def test_convert(self):
        appia = feature("Roma-Capua", [(12.5, 41.9), (12.9, 41.6), (13.5, 41.3), (14.25, 41.08)], lower=-312.0)
        side = feature("Side road", [(13.0, 42.0), (13.01, 42.002)], typ="Secondary Road", multi=False)
        tiny = feature("Tiny", [(10.0, 45.0), (10.0001, 45.0001)])  # one point after rounding: dropped
        data = ci.convert(collection(appia, side, tiny))
        self.assertEqual(hf.kind_of(data), hf.KIND_LINES)
        scale, digits, names, geoms, records = hf.decode(data)
        self.assertEqual((scale, digits), (hf.SCALE_YEARS, ci.DIGITS))
        self.assertEqual(names, ["Roma-Capua", "Side road"])
        self.assertEqual([(r[1], r[2], r[5]) for r in records],
                         [(-312, ci.DEFAULT_TO, ci.MAIN), (ci.DEFAULT_FROM, ci.DEFAULT_TO, ci.SECONDARY)])
        first = geoms[records[0][3]][0]
        self.assertEqual(first[0], (12.5, 41.9))
        self.assertEqual(first[-1], (14.25, 41.08))
        self.assertEqual(records[0][4], (12.5, 41.9), "label at the first point")

    def test_refuses_other_projections(self):
        c = collection(feature("x", [(0, 0), (1, 1)]))
        c["crs"]["properties"]["name"] = "urn:ogc:def:crs:OGC:1.3:CRS84"
        with self.assertRaises(ValueError):
            ci.convert(c)

    def test_bad_geometries_are_skipped(self):
        bad = {"type": "Feature", "geometry": None, "properties": {"Name": "x"}}
        point = {"type": "Feature", "geometry": {"type": "Point", "coordinates": [0, 0]}, "properties": {}}
        good = feature("ok", [(0, 0), (1, 1)])
        _, _, names, _, records = hf.decode(ci.convert(collection(bad, point, good)))
        self.assertEqual((names, len(records)), (["ok"], 1))


if __name__ == "__main__":
    unittest.main()
