#!/usr/bin/env python3
"""Tests for convert_awmc.py on made-up GeoJSON (no download)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_awmc as ca  # noqa: E402
import hist_format as hf  # noqa: E402

CRS = {"type": "name", "properties": {"name": ca.CRS}}


def feature(coords, multi=True, **props):
    geom = {"type": "MultiLineString" if multi else "LineString", "coordinates": coords}
    return {"type": "Feature", "properties": props, "geometry": geom}


def fc(*features, crs=CRS):
    out = {"type": "FeatureCollection", "features": list(features)}
    if crs:
        out["crs"] = crs
    return out


LINE = [[[12.0, 41.0], [12.5, 41.5]]]


class Periods(unittest.TestCase):
    def test_columns_and_letters(self):
        self.assertEqual(ca.span({"Roman": "1"}), (-30, 300))
        self.assertEqual(ca.span({"Hellenisti": "1", "Late_Antiq": "1"}), (-330, 640))
        self.assertEqual(ca.span({"timeperiod": "HR"}), (-330, 300))
        self.assertEqual(ca.span({"timeperiod": "ach"}), (-750, -30))
        self.assertEqual(ca.span({"Multi_peri": "1"}), ca.UNDATED)
        self.assertEqual(ca.span({"timeperiod": None, "Roman": None}), ca.UNDATED)
        self.assertEqual(ca.span({"timeperiod": "X?"}), ca.UNDATED)

    def test_names(self):
        self.assertEqual(ca.name_of({"Name": "Aqua_traiana"}, ca.AQUEDUCT), "Aqua traiana")
        self.assertEqual(ca.name_of({"en_name": "Trajan's aqueduct", "Name": "x"}, ca.AQUEDUCT), "Trajan's aqueduct")
        self.assertEqual(ca.name_of({"known": 1}, ca.WALL), "Wall")
        self.assertEqual(ca.name_of({"Name": "  "}, ca.CANAL), "Canal")


class Geometry(unittest.TestCase):
    def test_parts(self):
        self.assertEqual(ca.parts({"type": "LineString", "coordinates": [[1, 2], [1.00001, 2], [3, 4]]}),
                         [[(1.0, 2.0), (3.0, 4.0)]])
        self.assertEqual(ca.parts({"type": "MultiLineString", "coordinates": [[[1, 2], [1.0001, 2]], [[5, 5], [6, 6]]]}),
                         [[(5.0, 5.0), (6.0, 6.0)]], "a part that rounds to one point goes")
        self.assertEqual(ca.parts({"type": "Point", "coordinates": [1, 2]}), [])
        self.assertEqual(ca.parts(None), [])
        with self.assertRaises(ValueError):
            ca.parts({"type": "LineString", "coordinates": [[1500000, 2], [3, 4]]})

    def test_crs(self):
        with self.assertRaises(ValueError):
            ca.check_crs(fc(crs={"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::3857"}}))
        self.assertEqual(ca.check_crs(fc(crs=None)), [])


class Convert(unittest.TestCase):
    def test_works(self):
        data = ca.works({
            "aqueducts": fc(feature(LINE, Name="Aqua_Iulia", Roman="1"), feature(LINE, Multi_peri="1"),
                            feature(None)),
            "canals": fc(feature(LINE, Name="Fossa Augusta", timeperiod="RL")),
            "walls": fc(feature(LINE, timeperiod="ACH", known=1)),
        })
        self.assertEqual(hf.kind_of(data), hf.KIND_LINES)
        scale, digits, names, geoms, records = hf.decode(data)
        self.assertEqual((scale, digits), (hf.SCALE_YEARS, ca.DIGITS))
        self.assertEqual([(names[r[0]], r[1], r[2], r[5]) for r in records], [
            ("Aqua Iulia", -30, 300, ca.AQUEDUCT),
            ("Aqueduct", *ca.UNDATED, ca.AQUEDUCT),
            ("Fossa Augusta", -30, 640, ca.CANAL),
            ("Wall", -750, -30, ca.WALL),
        ])
        self.assertEqual(records[0][4], (12.0, 41.0), "label at the first point")

    def test_provinces(self):
        data = ca.provinces({
            "provinces-200": fc(feature(LINE[0], multi=False), feature(LINE[0], multi=False)),
            "provinces-diocletian": fc(feature(LINE[0], multi=False, Id=0)),
        })
        _, _, names, geoms, records = hf.decode(data)
        self.assertEqual([(r[1], r[2], r[5]) for r in records],
                         [(*ca.PROVINCES_200, 1), (*ca.PROVINCES_200, 1), (*ca.PROVINCES_LATE, 2)])
        self.assertEqual(len(names), 2)
        self.assertEqual(len({r[3] for r in records}), 3)


if __name__ == "__main__":
    unittest.main()
