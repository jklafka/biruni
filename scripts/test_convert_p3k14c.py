#!/usr/bin/env python3
"""Tests for convert_p3k14c.py on a made-up curve and dates (no download)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_p3k14c as cp  # noqa: E402
import dated_points  # noqa: E402


def curve_text():
    """cal BP 0..8000 every 10 years: 14C age equal to cal BP, sigma 10,
    except a plateau at 14C 2450 from cal BP 2400 to 2700 (like the
    Hallstatt plateau)."""
    rows = ["# made-up curve", "# CAL BP, 14C age,Sigma,Delta 14C,Sigma"]
    for cal in range(8000, -1, -10):
        c14 = 2450 if 2400 <= cal <= 2700 else cal
        rows.append(f"{cal},{c14},10,0,0")
    return "\n".join(rows) + "\n"


HEAD = "LabID,Age,Error,Material,Taxa,d13C,Method,Long,Lat,LocAccuracy,Period,SiteID,SiteName,Country,Province,Continent,Source,Reference\n"


def row(lab, age, err, lon, lat, acc, name="", country="", province="", site_id=""):
    return f"{lab},{age},{err},,,,,{lon},{lat},{acc},,{site_id},{name},{country},{province},,,\n"


DATES = HEAD + "".join([
    # A site with two phases: 3000 and 2900 BP, then 1000 BP.
    row("A-1", 3000, 30, 10.0, 50.0, 2, "Hilltop", "Germany", "Hesse"),
    row("A-2", 2900, 30, 10.0, 50.0, 2, "Hilltop", "Germany", "Hesse"),
    row("A-3", 1000, 30, 10.0, 50.0, 2, "hilltop", "Germany", "Hesse"),
    # A blurred county: two sites, one area.
    row("B-1", 4000, 50, -92.5, 38.5, 1, "", "USA", "Missouri", "23XX1"),
    row("B-2", 4100, 50, -92.5, 38.5, 1, "", "USA", "Missouri", "23XX2"),
    # Too old for the slider; only a country; beyond the curve; bad rows.
    row("C-1", 7000, 40, 20.0, 40.0, 3, "Old cave", "Greece"),
    row("D-1", 2000, 40, "", "", 0, "Somewhere", "Peru"),
    row("E-1", 9000, 40, 21.0, 41.0, 3, "Too old for the curve", "Greece"),
    row("F-1", "abc", 40, 22.0, 42.0, 2, "Bad age"),
    row("G-1", 2000, 40, 200.0, 42.0, 2, "Bad longitude"),
    # On the plateau: a wide range.
    row("H-1", 2450, 20, 12.0, 45.0, 3, "Plateau site", "Italy"),
])


class ConvertP3k14c(unittest.TestCase):
    def setUp(self):
        self.curve = cp.Curve(curve_text())

    def test_calibration(self):
        # 3000 +- 30 against sigma 10: within 2 * 31.6 = 63 years.
        lo, hi = self.curve.calibrate(3000, 30)
        self.assertEqual((lo, hi), (3060, 2940))
        self.assertEqual((cp.year_of(lo), cp.year_of(hi)), (-1111, -991))
        # The plateau spreads a date over all of it.
        lo, hi = self.curve.calibrate(2450, 20)
        self.assertEqual((lo, hi), (2700, 2400))
        self.assertIsNone(self.curve.calibrate(9000, 40))
        self.assertIsNone(self.curve.calibrate(-500, 10))
        with self.assertRaises(ValueError):
            cp.Curve("# nothing\n1,2,3\n")

    def test_years_sizes_phases(self):
        self.assertEqual([cp.year_of(b) for b in (0, 1949, 1950, 1951, 3000)], [1950, 1, -1, -2, -1051])
        self.assertEqual([cp.size_of(n) for n in (1, 2, 3, 4, 10, 29, 30)], [0, 1, 1, 2, 3, 3, 4])
        self.assertEqual(cp.phases([(-100, 0), (-1200, -1000), (300, 400), (-1050, -900)]),
                         [[-1200, -900, 2], [-100, 400, 2]])
        self.assertEqual(cp.phases([]), [])

    def test_convert(self):
        title, linger, cats, points = dated_points.decode(cp.convert(DATES, curve_text()))
        self.assertEqual((linger, cats), (0, cp.CATEGORIES))
        got = [(p["name"], p["from"], p["to"], cats[p["category"]], p["size"], p["info"]) for p in points]
        self.assertEqual(got, [
            # 4100 +- 50 reaches 102 years: 4200 to 3900 BP (two sites by SiteID).
            ("Missouri, USA", -2251, -1951, "Area (province or county)", 1, "2 dates · 2 sites, blurred to the area"),
            # 3060 to 2840 BP, the two dates within GAP of each other; the
            # 1000 BP date ("hilltop", same site) is a phase of its own.
            ("Hilltop", -1111, -891, "Site", 1, "2 dates · Hesse, Germany"),
            ("Plateau site", -751, -451, "Site", 0, "1 date · Italy"),
            ("Hilltop", 890, 1010, "Site", 0, "1 date · Hesse, Germany"),
        ])
        self.assertEqual(cp.convert(DATES, curve_text()), cp.convert(DATES, curve_text()), "deterministic")


if __name__ == "__main__":
    unittest.main()
