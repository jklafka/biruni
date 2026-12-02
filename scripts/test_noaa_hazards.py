#!/usr/bin/env python3
"""Tests for fetch_noaa_hazards.py (without the network: canned API items)
and convert_noaa_hazards.py."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_noaa_hazards as cv  # noqa: E402
import dated_points  # noqa: E402
import fetch_noaa_hazards as fe  # noqa: E402

EQ = {"id": 64, "year": 115, "month": 12, "day": 13, "locationName": "TURKEY:  ANTAKYA (ANTIOCH)",
      "latitude": 36.1, "longitude": 36.1, "eqMagnitude": 7.5, "deathsTotal": 260000,
      "deaths": 260000, "tsunamiEventId": 7, "country": "TURKEY"}
VOLCANO = {"id": 1, "year": 1169, "month": 2, "day": 4, "name": "Etna", "location": "Italy",
           "country": "Italy", "latitude": 37.748, "longitude": 14.999, "deathsTotal": 16000}
TSUNAMI = {"id": 9, "year": -1610, "locationName": "THERA ISLAND (SANTORINI), GREECE",
           "country": "GREECE", "latitude": 36.4, "longitude": 25.4, "causeCode": 6,
           "eventValidity": 4, "maxWaterHeight": 90}
QUAKE_TSUNAMI = {"id": 10, "year": 2004, "locationName": "INDONESIA: SUMATRA", "country": "INDONESIA",
                 "latitude": 3.3, "longitude": 96.0, "causeCode": 1, "eventValidity": 4}
NO_POSITION = {"id": 305, "year": 1670, "locationName": "SEIONAIKAI, JAPAN", "causeCode": 9,
               "eventValidity": 4}


def snapshot(*rows):
    return fe.write(list(rows), "2026-12-01")


class Fetch(unittest.TestCase):
    def test_rows(self):
        self.assertEqual(
            fe.row("E", EQ),
            ["E", "64", "115", "12", "13", "36.1", "36.1", "TURKEY: ANTAKYA (ANTIOCH)", "TURKEY",
             "7.5", "260000", "1"])
        self.assertEqual(fe.row("V", VOLCANO)[9:], ["", "16000", "Italy"], "no VEI")
        self.assertEqual(fe.row("T", TSUNAMI)[9:], ["90", "", "6:4"])
        self.assertIsNone(fe.row("T", NO_POSITION))
        self.assertIsNone(fe.row("E", dict(EQ, year=None)))
        self.assertIsNone(fe.row("E", dict(EQ, latitude=float("nan"))))

    def test_text_is_cleaned(self):
        r = fe.row("E", dict(EQ, locationName="A\tB\nC  D"))
        self.assertEqual(r[7], "A B C D")

    def test_pages_and_order(self):
        pages = [{"items": [dict(EQ, id=5), NO_POSITION]}, {"items": [dict(EQ, id=2)]}]
        rows = fe.rows_from_pages("E", pages) + fe.rows_from_pages("V", [{"items": [VOLCANO]}])
        text = snapshot(*rows)
        lines = text.splitlines()
        self.assertEqual(lines[0], "MAPSNOAA1\t2026-12-01")
        self.assertEqual([l.split("\t")[:2] for l in lines[1:]], [["E", "2"], ["E", "5"], ["V", "1"]])
        self.assertTrue(text.endswith("\n"))


class Convert(unittest.TestCase):
    def points(self, *items):
        rows = [fe.row(k, i) for k, i in items]
        _, linger, cats, points = dated_points.decode(cv.convert(snapshot(*rows)))
        self.assertEqual((linger, cats), (cv.LINGER, cv.CATEGORIES))
        return points

    def test_earthquake(self):
        [p] = self.points(("E", EQ))
        self.assertEqual(p["name"], "Antakya (Antioch)")
        self.assertEqual((p["from"], p["to"], p["category"]), (115, 115, 0))
        self.assertEqual(p["size"], 4, "260,000 deaths")
        self.assertEqual(p["info"], "M7.5 · 260,000 deaths · Antakya (Antioch), Turkey · tsunami")

    def test_eruption_and_tsunamis(self):
        points = self.points(("V", VOLCANO), ("T", TSUNAMI), ("T", QUAKE_TSUNAMI),
                             ("T", dict(TSUNAMI, id=11, eventValidity=2)))
        self.assertEqual([p["name"] for p in points], ["Thera Island (Santorini)", "Etna"],
                         "by year; earthquake and doubtful tsunamis left out")
        thera, etna = points
        self.assertEqual(thera["info"], "from volcano · waves to 90 m · Thera Island (Santorini), Greece")
        self.assertEqual((thera["category"], thera["from"]), (2, -1610))
        self.assertEqual(etna["info"], "16,000 deaths · Italy")
        self.assertEqual((etna["category"], etna["size"]), (1, 3))

    def test_places(self):
        self.assertEqual(cv.place_parts("INDONESIA: SUMATRA: ACEH: OFF WEST COAST", "INDONESIA"),
                         ("Sumatra", "Sumatra, Aceh, Off West Coast, Indonesia"))
        self.assertEqual(cv.place_parts("CHINA: XI'AN", "CHINA"), ("Xi'an", "Xi'an, China"))
        self.assertEqual(cv.place_parts("SEIONAIKAI, JAPAN", "JAPAN"), ("Seionaikai", "Seionaikai, Japan"))
        self.assertEqual(cv.place_parts("", ""), ("Unknown place", ""))

    def test_sizes(self):
        self.assertEqual([cv.size_of("E", m, None) for m in (5.9, 6, 7, 7.8, 8.5, None)], [0, 1, 2, 3, 4, 0])
        self.assertEqual([cv.size_of("V", v, None) for v in (2, 3, 4, 5, 6, 7)], [0, 1, 2, 3, 4, 4])
        self.assertEqual([cv.size_of("T", None, d) for d in (99, 100, 1000, 10000, 100000)], [0, 1, 2, 3, 4])
        self.assertEqual(cv.size_of("E", 6.1, 20000), 3, "the larger of strength and deaths")

    def test_bad_snapshot(self):
        with self.assertRaises(ValueError):
            cv.convert("MAPSNOAA0\t2026\n")
        with self.assertRaises(ValueError):
            cv.convert("MAPSNOAA1\t2026\nE\t1\t2\n")

    def test_committed_output_is_current(self):
        root = Path(__file__).parent.parent
        text = (root / "data-src" / "noaa_hazards.tsv").read_text(encoding="utf-8")
        self.assertEqual(cv.convert(text), (root / "assets" / "data" / "points_hazards.tsv").read_bytes())


if __name__ == "__main__":
    unittest.main()
