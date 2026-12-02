#!/usr/bin/env python3
"""Tests for convert_pleiades.py on made-up tables (no download)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_pleiades as cp  # noqa: E402
import dated_points  # noqa: E402

BOM = "﻿"


def csv_text(header, rows):
    out = [",".join(header)]
    for r in rows:
        out.append(",".join(f'"{v}"' if "," in v else v for v in r))
    return BOM + "\r\n".join(out) + "\r\n"


def bbox(x0, y0, x1, y1):
    return f"POLYGON (({x0} {y0}, {x0} {y1}, {x1} {y1}, {x1} {y0}, {x0} {y0}))"


PLACES = csv_text(["id", "title", "representative_latitude", "representative_longitude",
                   "bounding_box_wkt", "location_precision"], [
    ["1", "Roma", "41.89", "12.49", bbox(12.0, 41.7, 12.7, 43.8), "rough"],
    ["2", "Ostia", "41.75", "12.29", bbox(12.28, 41.74, 12.30, 41.76), "precise"],
    ["3", "Mons Albanus", "41.75", "12.70", bbox(12.7, 41.75, 12.7, 41.75), "precise"],
    ["4", "Villa  of the Quintilii", "41.83", "12.55", bbox(12.55, 41.83, 12.55, 41.83), "precise"],
    ["5", "Somewhere vague", "40.0", "15.0", bbox(13.0, 39.0, 17.0, 41.0), "rough"],
    ["6", "Small rough fort", "45.0", "10.0", bbox(10.0, 45.0, 10.1, 45.05), "rough"],
    ["7", "No coordinates", "", "", "", "precise"],
    ["8", "Undated", "40.5", "14.0", bbox(14.0, 40.5, 14.0, 40.5), "precise"],
    ["10", "Halys (river)", "39.9", "35.2", bbox(35.2, 39.9, 35.2, 39.9), "precise"],
])
POINTS = csv_text(["place_id", "year_after_which", "year_before_which"], [
    ["2", "-750", "-550"], ["2", "-30", "300"], ["3", "-30", "300"], ["4", "300", "100"],
    ["5", "-30", "300"], ["6", "-30", "300"], ["7", "-30", "300"], ["8", "", ""], ["10", "-30", "300"],
])
POLYGONS = csv_text(["place_id", "year_after_which", "year_before_which"], [["2", "300", "640"]])
NAMES = csv_text(["place_id", "year_after_which", "year_before_which"], [
    ["1", "-750", "640"], ["1", "1700", "2100"], ["2", "-2600000", "-2500"],
])
PLACE_TYPES = csv_text(["place_id", "place_type"], [
    ["1", "urban"], ["1", "settlement"], ["2", "port"], ["2", "settlement"], ["3", "mountain"],
    ["4", "villa"], ["5", "settlement"], ["6", "fort"], ["7", "settlement"], ["8", "settlement"],
    ["10", "settlement"], ["10", "river"],
])
TYPES = csv_text(["key", "term", "definition"], [
    ["urban", "urban area", "x"], ["settlement", "settlement", "x"], ["port", "port", "x, y"],
])
CONNECTIONS = csv_text(["place_id", "connects_to"],
                       [["2", "https://pleiades.stoa.org/places/1"]] * 4
                       + [["9", "https://pleiades.stoa.org/places/1/"]] * 5)


def convert():
    return cp.convert(PLACES, POINTS, POLYGONS, NAMES, PLACE_TYPES, TYPES, CONNECTIONS)


class ConvertPleiades(unittest.TestCase):
    def test_helpers(self):
        self.assertEqual(cp.year("-30"), -30)
        self.assertEqual(cp.year("0"), 1)
        self.assertEqual(cp.year("-2600000"), cp.EARLIEST)
        self.assertEqual(cp.year("2100"), cp.LATEST)
        self.assertIsNone(cp.year(" "))
        self.assertAlmostEqual(cp.bbox_extent(bbox(12.0, 41.7, 12.7, 43.8)), 2.1)
        self.assertEqual(cp.bbox_extent("POLYGON ((1 1, 1 1, 1 1, 1 1))"), 0)
        self.assertEqual(cp.bbox_extent(""), float("inf"))
        self.assertEqual(cp.bbox_extent("POLYGON ((1 2, 3))"), float("inf"))
        self.assertEqual([cp.size_of(n) for n in (0, 1, 2, 3, 8, 19, 20, 546)], [0, 1, 1, 2, 3, 3, 4, 4])
        self.assertEqual(cp.place_id("https://pleiades.stoa.org/places/423025/"), "423025")

    def test_convert(self):
        _, linger, cats, points = dated_points.decode(convert())
        self.assertEqual((linger, cats), (0, [c for c, _ in cp.CATEGORIES]))
        by = {p["name"]: p for p in points}
        # Mountains, rivers (even if also a settlement), wide rough boxes,
        # no coordinates and no years are out.
        self.assertEqual(sorted(by), ["Ostia", "Roma", "Small rough fort", "Villa of the Quintilii"])
        # Roma: rough over 2 degrees, kept for its 9 connections (size 3);
        # its modern name does not stretch it to today.
        roma = by["Roma"]
        self.assertEqual((roma["from"], roma["to"], roma["size"]), (-750, 640, 3))
        self.assertEqual(roma["info"], "urban area, settlement")
        self.assertEqual(roma["category"], 0)
        # Ostia: points, a polygon and a name; the name's Palaeolithic
        # start is clamped. 4 connections: size 2. Settlement before port.
        ostia = by["Ostia"]
        self.assertEqual((ostia["from"], ostia["to"], ostia["size"]), (cp.EARLIEST, 640, 2))
        self.assertEqual((ostia["category"], ostia["info"]), (0, "port, settlement"))
        # Reversed years are put in order; the villa's category and its
        # unknown type key spelled out; whitespace in titles collapsed.
        villa = by["Villa of the Quintilii"]
        self.assertEqual((villa["from"], villa["to"]), (100, 300))
        self.assertEqual((cats[villa["category"]], villa["info"]), ("Villa or estate", "villa"))
        self.assertEqual(cats[by["Small rough fort"]["category"]], "Military")
        froms = [p["from"] for p in points]
        self.assertEqual(froms, sorted(froms))
        self.assertEqual(convert(), convert(), "deterministic")

    def test_every_category_type_is_unique(self):
        seen = [t for _, types in cp.CATEGORIES for t in types.split()]
        self.assertEqual(len(seen), len(set(seen)))


if __name__ == "__main__":
    unittest.main()
