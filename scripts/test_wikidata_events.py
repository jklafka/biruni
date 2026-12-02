#!/usr/bin/env python3
"""Tests for fetch_wikidata_events.py and convert_wikidata_events.py,
without the network."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_wikidata_events as cw  # noqa: E402
import dated_points  # noqa: E402
import fetch_wikidata_events as fw  # noqa: E402


def b(e, start, label="", end=None, coord=None, place=None, links="10", part=None):
    out = {"e": {"value": "http://www.wikidata.org/entity/" + e}, "start": {"value": start},
           "links": {"value": links}}
    for k, v in (("label", label), ("end", end), ("coord", coord), ("placeCoord", place), ("part", part)):
        if v:
            out[k] = {"value": v}
    return out


class Fetch(unittest.TestCase):
    def test_years(self):
        self.assertEqual(fw.calendar_year("-0489-08-07T00:00:00Z"), -490)
        self.assertEqual(fw.calendar_year("0000-01-01T00:00:00Z"), -1)
        self.assertEqual(fw.calendar_year("0001-01-01T00:00:00Z"), 1)
        self.assertEqual(fw.calendar_year("1815-06-18T00:00:00Z"), 1815)
        self.assertEqual(fw.calendar_year("-10000-01-01T00:00:00Z"), -10001)

    def test_points(self):
        self.assertEqual(fw.point("Point(14.5 41.3)"), (41.3, 14.5))
        self.assertEqual(fw.point("POINT(14.5 41.3)"), (41.3, 14.5), "QLever's case")
        self.assertIsNone(fw.point("<http://www.wikidata.org/entity/Q405> Point(1 2)"), "the Moon")
        self.assertIsNone(fw.point("http://www.wikidata.org/entity/Q405 POINT(1 2)"), "the Moon")
        self.assertIsNone(fw.point("Point(200 1)"))
        self.assertIsNone(fw.point("Point(a b)"))
        self.assertIsNone(fw.point(""))

    def test_merge_and_render(self):
        rows = {}
        fw.rows_from_bindings("B", [
            b("Q31900", "-0489-08-07T00:00:00Z", "Battle of Marathon", place="Point(23.97 38.15)",
              links="80", part="Greco-Persian Wars"),
            b("Q31900", "-0489-09-12T00:00:00Z", "Battle of Marathon", coord="Point(23.98 38.12)", links="80"),
            b("Q9", "1914-08-01T00:00:00Z", "", coord="Point(1 1)"),
            b("Q8", "1914-08-01T00:00:00Z", "On the Moon", coord="http://www.wikidata.org/entity/Q405 POINT(1 1)"),
        ], rows)
        fw.rows_from_bindings("S", [
            b("Q100", "1683-07-14T00:00:00Z", "Battle\tof  Vienna", end="1683-09-12T00:00:00Z",
              coord="Point(16.37 48.21)", part="Great Turkish War"),
            b("Q100", "1683-07-14T00:00:00Z", "Battle of Vienna", coord="Point(16.37 48.21)",
              part="Austro-Turkish War"),
        ], rows)
        self.assertNotIn("Q9", rows, "no English label")
        text = fw.render(rows, "2026-12-02")
        self.assertEqual(text.split("\n"), [
            "MAPSWDEVENTS1\t2026-12-02",
            # Own coordinates beat the location's.
            "Q100\tS\t1683\t1683\t48.2100\t16.3700\t10\tBattle of Vienna\tAustro-Turkish War",
            "Q31900\tB\t-490\t-490\t38.1200\t23.9800\t80\tBattle of Marathon\tGreco-Persian Wars",
            "",
        ])


SNAPSHOT = "\n".join([
    "MAPSWDEVENTS1\t2026-12-02",
    "Q31900\tB\t-490\t-490\t38.12\t23.98\t80\tBattle of Marathon\tGreco-Persian Wars",
    "Q100\tS\t1683\t1683\t48.21\t16.37\t20\tSiege of Vienna\t",
    "Q200\tT\t1648\t1648\t52.0\t7.6\t40\tPeace of Westphalia\t",
    "Q300\tB\t1337\t1453\t50.0\t2.0\t3\tA battle with a war's dates\t",
    "Q400\tB\t2031\t2031\t0\t0\t1\tIn the future\t",
    "Q500\tS\t1939\t1945\t52.0\t21.0\t2\tSiege lasting years\t",
]) + "\n"


class Convert(unittest.TestCase):
    def test_sizes(self):
        self.assertEqual([cw.size_of(n) for n in (0, 4, 5, 15, 30, 59, 60, 300)], [0, 0, 1, 2, 3, 3, 4, 4])

    def test_convert(self):
        title, linger, cats, points = dated_points.decode(cw.convert(SNAPSHOT))
        self.assertEqual((linger, cats), (cw.LINGER, cw.CATEGORIES))
        got = [(p["name"], p["from"], p["to"], cats[p["category"]], p["size"], p["info"]) for p in points]
        self.assertEqual(got, [
            ("Battle of Marathon", -490, -490, "Battle", 4, "part of Greco-Persian Wars"),
            ("A battle with a war's dates", 1337, 1337, "Battle", 0, ""),
            ("Peace of Westphalia", 1648, 1648, "Treaty", 3, ""),
            ("Siege of Vienna", 1683, 1683, "Siege", 2, ""),
            ("Siege lasting years", 1939, 1945, "Siege", 0, ""),
        ])

    def test_bad_input(self):
        with self.assertRaises(ValueError):
            cw.convert("MAPSNOAA1\tx\n")
        with self.assertRaises(ValueError):
            cw.convert("MAPSWDEVENTS1\tx\nQ1\tX\t1\t1\t0\t0\t1\ta\t\n")
        with self.assertRaises(ValueError):
            cw.convert("MAPSWDEVENTS1\tx\nQ1\tB\t1\t1\t0\t0\n")


if __name__ == "__main__":
    unittest.main()
