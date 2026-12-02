#!/usr/bin/env python3
"""Tests for convert_cliwoc.py on a made-up GeoPackage table (no download)."""
import datetime
import os
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_cliwoc as cc  # noqa: E402
import hist_format as hf  # noqa: E402


def d(y, m, dd):
    return datetime.date(y, m, dd).toordinal()


class Helpers(unittest.TestCase):
    def test_nations(self):
        self.assertEqual(cc.nation("NL"), (1, "Dutch"))
        self.assertEqual(cc.nation("FR"), (4, "French"))
        self.assertEqual(cc.nation("US"), (5, "American"))
        self.assertEqual(cc.nation(""), (5, "Other"))

    def test_km(self):
        self.assertAlmostEqual(cc.km((0, 0), (1, 0)), 111.19, places=1)
        self.assertAlmostEqual(cc.km((179.5, 0), (-179.5, 0)), 111.19, places=1)
        self.assertAlmostEqual(cc.km((10, 90), (-100, 90)), 0, places=6)

    def test_days(self):
        self.assertEqual(cc.day(1800, 2, 30), None)
        self.assertEqual(cc.day(1800, 13, 1), None)
        self.assertEqual(cc.day(None, 1, 1), None)
        self.assertEqual(cc.day(1800, 3, 1) - cc.day(1800, 2, 28), 1, "1800 is not a leap year")

    def test_voyages_split_at_silences(self):
        fixes = [(d(1790, 1, 1), 0, 0), (d(1790, 1, 31), 1, 0), (d(1790, 3, 3), 2, 0), (d(1790, 3, 4), 3, 0)]
        self.assertEqual([len(v) for v in cc.voyages(fixes)], [2, 2])
        self.assertEqual(cc.voyages([]), [])

    def test_track_breaks_at_jumps_and_the_seam(self):
        t = d(1800, 1, 1)
        fixes = [(t, 170, 0), (t + 1, 172, 0), (t + 2, 174, 0),
                 # A misread position, alone between two breaks: it goes.
                 (t + 3, 100, 40), (t + 4, 176, 0), (t + 5, 178, 0),
                 # Over the 180th meridian.
                 (t + 6, -179.5, 0), (t + 7, -177.5, 0)]
        self.assertEqual(cc.track(fixes), [
            [(170.0, 0.0), (174.0, 0.0)],
            [(176.0, 0.0), (178.0, 0.0)],
            [(-179.5, 0.0), (-177.5, 0.0)],
        ])
        # Ten silent days allow ten days' sailing.
        far = [(t, 0, 0), (t + 10, 40, 0)]
        self.assertEqual(len(cc.track(far)), 1)
        self.assertEqual(cc.track([(t, 1, 1)]), [])


class Convert(unittest.TestCase):
    def test_geopackage_to_hist(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "slim.gpkg")
            con = sqlite3.connect(path)
            con.execute('CREATE TABLE cliwoc_slim (fid INTEGER PRIMARY KEY, geom POINT, YR INTEGER, MO INTEGER,'
                        ' DY INTEGER, HR REAL, latitude REAL, longitude REAL, ID INTEGER, C1 TEXT, date TEXT,'
                        ' dys_since_start INTEGER)')
            rows = [
                # Logbook 7, British, written out of order, two voyages.
                (1799, 12, 31, 12, 50.0, -5.0, 7, "UK"), (1799, 12, 30, 12, 50.0, -4.0, 7, "UK"),
                (1800, 1, 1, 12, 49.0, -6.0, 7, "UK"),
                (1801, 6, 1, 12, 10.0, -30.0, 7, "UK"), (1801, 6, 2, 12, 9.0, -31.0, 7, "UK"),
                # Logbook 3, Dutch, with a bad date and a missing position.
                (1790, 5, 1, 12, -34.0, 18.0, 3, "NL"), (1790, 2, 30, 12, -35.0, 19.0, 3, "NL"),
                (1790, 5, 2, 12, None, None, 3, "NL"), (1790, 5, 3, 12, -35.0, 20.0, 3, "NL"),
                # Logbook 9, a single position.
                (1795, 1, 1, 12, 0.0, 0.0, 9, "SE"),
            ]
            con.executemany("INSERT INTO cliwoc_slim (YR, MO, DY, HR, latitude, longitude, ID, C1)"
                            " VALUES (?, ?, ?, ?, ?, ?, ?, ?)", rows)
            con.commit()
            con.close()
            books = cc.read(path)
        self.assertEqual(sorted(books), [3, 7, 9])
        self.assertEqual([f[1:] for f in books[7][1][:3]], [(-4.0, 50.0), (-5.0, 50.0), (-6.0, 49.0)])
        self.assertEqual(len(books[3][1]), 2)
        data = cc.convert(books)
        self.assertEqual(hf.kind_of(data), hf.KIND_LINES)
        scale, digits, names, geoms, records = hf.decode(data)
        self.assertEqual((scale, digits), (hf.SCALE_YEARS, cc.DIGITS))
        got = [(names[r[0]], r[1], r[2], r[5], len(geoms[r[3]])) for r in records]
        self.assertEqual(got, [
            ("Dutch voyage, 1790-05-01", 1790, 1790 + cc.LINGER, 1, 1),
            ("British voyage, 1799-12-30", 1799, 1800 + cc.LINGER, 2, 1),
            ("British voyage, 1801-06-01", 1801, 1801 + cc.LINGER, 2, 1),
        ])


if __name__ == "__main__":
    unittest.main()
