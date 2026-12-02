#!/usr/bin/env python3
"""Tests for convert_darmc_shipwrecks.py on made-up rows (no download)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_darmc_shipwrecks as cw  # noqa: E402
import dated_points  # noqa: E402

HEAD = ["Name 1", "Name 2", "Latitude", "Longitude", "Start Date", "End Date", "Depth", "Cargo 1", "Cargo 2", "Cargo 3"]


def row(name, lat, lon, start, end, depth="", c1="", c2="", c3=""):
    return [name, "", lat, lon, start, end, depth, c1, c2, c3]


class Helpers(unittest.TestCase):
    def test_years(self):
        self.assertEqual(cw.calendar(-25), -25)
        self.assertEqual(cw.calendar(0), 1)
        self.assertEqual(cw.calendar(1499.6), 1500)
        self.assertEqual(cw.span_text(-300, -100), "300 to 100 BCE")
        self.assertEqual(cw.span_text(-25, 50), "25 BCE to 50 CE")
        self.assertEqual(cw.span_text(200, 400), "200 to 400 CE")
        self.assertEqual(cw.span_text(117, 117), "117 CE")
        self.assertEqual(cw.span_text(-50, -50), "50 BCE")

    def test_numbers(self):
        self.assertEqual(cw.number(" 42.5 "), 42.5)
        self.assertIsNone(cw.number(""))
        self.assertIsNone(cw.number("ca 40"))
        self.assertIsNone(cw.number("nan"))
        self.assertIsNone(cw.number("inf"))


class Convert(unittest.TestCase):
    def test_convert(self):
        rows = [HEAD,
                row("Madrague de Giens", "43.03", "6.1", "-75", "-60", "18", "amphoras", "ceramic", "amphoras"),
                row("Undated", "40", "10", "0", "0", "", "metal"),
                row("No dates", "40", "10", "", "", "", "metal"),
                row("No place", "", "10", "100", "200"),
                row("Bad place", "95", "10", "100", "200"),
                row("  Yassi   Ada 1 ", "36.98", "27.18", "626", "625", "36", "Amphoras", "nothing reported"),
                row("Vague", "38", "15", "0", "500", "", "Marble"),
                row("Bell", "50", "0", "1400", "1450", "", "church bell"),
                row("Odd cargo", "35", "25", "300", "350", "-1", "a piatto")]
        _, linger, cats, points = dated_points.decode(cw.convert(rows))
        self.assertEqual((linger, cats), (0, cw.CATEGORIES))
        got = [(p["name"], p["from"], p["to"], cats[p["category"]], p["size"], p["info"]) for p in points]
        self.assertEqual(got, [
            ("Madrague de Giens", -75, -60, "Amphoras", 1, "amphoras, ceramic · 75 to 60 BCE · 18 m deep"),
            ("Vague", 1, 500, "Stone and marble", 0, "marble · 1 to 500 CE"),
            ("Odd cargo", 300, 350, "Other or unknown", 1, "a piatto · 300 to 350 CE"),
            ("Yassi Ada 1", 625, 626, "Amphoras", 1, "amphoras · 625 to 626 CE · 36 m deep"),
            ("Bell", 1400, 1450, "Metal and coins", 1, "church bell · 1400 to 1450 CE"),
        ])

    def test_wrong_sheet(self):
        with self.assertRaises(ValueError):
            cw.convert([["Readme"], ["x"]])
        with self.assertRaises(ValueError):
            cw.convert([])


if __name__ == "__main__":
    unittest.main()
