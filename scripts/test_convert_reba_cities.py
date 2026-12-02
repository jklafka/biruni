#!/usr/bin/env python3
"""Tests for convert_reba_cities.py on made-up tables (no download)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_reba_cities as rc  # noqa: E402
import dated_points  # noqa: E402

HEAD = "City,OtherName,Country,Latitude,Longitude,Certainty"
CHANDLER = HEAD + ",BC_430,AD_100,AD_361,AD_800,AD_1200\r\n" + "\r\n".join([
    'Rome,,Italy,41.8947,12.4839,1,35000,450000,,,0',
    'Istanbul,"Constantinople, Byzantium",Turkey,41.0053,28.9769,1,,,300000,,',
    'Springfield,Illinois,United States of America,39.8,-89.65,1,,,,,40000',
    'Peoria,Illinois,United States of America,40.69,-89.59,3,,,,,30000',
    'Nowhere,,X,abc,12,1,1000,,,,',
])
ANCIENT = HEAD + ",BC_500,AD_1,AD_100\r\n" + "\r\n".join([
    'Roma,Rome,Italy,41.9,12.5,1,100000,800000,999',
    'Byzantium,,Turkey,41.01,28.98,2,20000,,',
    'Ur,,Iraq,30.96,46.10,1,10000,,',
])
MODERN = HEAD + ",AD_2000\r\n" + 'Istanbul,Constantinople,Turkey,41.0,28.97,1,8744000\r\n'


def decode():
    title, linger, cats, points = dated_points.decode(rc.convert([CHANDLER, ANCIENT, MODERN]))
    return title, linger, cats, points


class ConvertCities(unittest.TestCase):
    def test_years_and_sizes(self):
        self.assertEqual([rc.year_of(c) for c in ("BC_3700", "BC_1", "AD_1", "AD_2000")], [-3700, -1, 1, 2000])
        for bad in ("AD_0", "BC_", "XX_100", "AD_1a"):
            self.assertIsNone(rc.year_of(bad))
        self.assertEqual([rc.size_of(p) for p in (5000, 20000, 49999, 150000, 500000, 9e6)], [0, 1, 1, 3, 4, 4])

    def test_bad_header(self):
        with self.assertRaises(ValueError):
            rc.rows("Name,Lat\r\n")
        with self.assertRaises(ValueError):
            rc.rows(HEAD + ",AD_0\r\n")

    def test_merge(self):
        _, linger, cats, points = decode()
        self.assertEqual((linger, cats), (0, ["City"]))
        by = {}
        for p in points:
            by.setdefault(p["name"], []).append(p)
        # 430 BCE to 1 CE is over MAX_GAP, so 430 BCE holds 50 years.
        # Roma matches Rome by name within a degree: one city, Chandler's
        # name, position and value for 100 CE (450,000, not 999).
        self.assertNotIn("Roma", by)
        rome = by["Rome"]
        self.assertEqual([(p["from"], p["to"]) for p in rome], [(-500, -431), (-430, -381), (1, 99), (100, 149)])
        self.assertIn("pop. 450,000 in 100 CE (Chandler)", rome[3]["info"])
        self.assertIn("pop. 800,000 in 1 CE (Modelski)", rome[2]["info"])
        self.assertEqual(rome[1]["lat"], 41.8947)
        # Byzantium is under 5 km from Istanbul: the same city, and the
        # 361 record holds 50 years (the next, 2000, is too far).
        self.assertNotIn("Byzantium", by)
        ist = by["Istanbul"]
        self.assertEqual([(p["from"], p["to"]) for p in ist], [(-500, -451), (361, 410), (2000, 2024)])
        self.assertIn("also Constantinople, Byzantium", ist[0]["info"])
        self.assertEqual(ist[2]["size"], 4)
        # US states are not names: Springfield and Peoria stay apart.
        self.assertEqual(len(by["Springfield"]), 1)
        self.assertIn("Illinois, United States of America", by["Peoria"][0]["info"])
        self.assertIn("location uncertain", by["Peoria"][0]["info"])
        # Bad coordinates and zero populations are no record.
        self.assertNotIn("Nowhere", by)
        self.assertEqual(rome[-1]["from"], 100, "the 0 of 1200 is not a record")
        self.assertIn("Ur", by)

    def test_no_year_zero_and_order(self):
        cities = rc.merge([(rc.rows(HEAD + ",BC_1,AD_1\r\nA,,X,1,1,1,5000,6000\r\n"), "C")])
        points = rc.points(cities)
        self.assertEqual([(p["from"], p["to"]) for p in points], [(-1, -1), (1, 50)])
        data = rc.convert([CHANDLER, ANCIENT, MODERN])
        froms = [p["from"] for p in dated_points.decode(data)[3]]
        self.assertEqual(froms, sorted(froms))
        self.assertEqual(data, rc.convert([CHANDLER, ANCIENT, MODERN]), "deterministic")


if __name__ == "__main__":
    unittest.main()
