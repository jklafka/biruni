#!/usr/bin/env python3
"""Tests for convert_notable_people.py on made-up rows (no download)."""
import csv
import gzip
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import convert_notable_people as cn  # noqa: E402
import dated_points  # noqa: E402

FIELDS = ["name", "birth", "death", "updated_death_date", "death_estimation", "bpla1", "bplo1",
          "ranking_visib_5criteria", "level1_main_occ", "level3_main_occ", "citizenship_1_b"]


def row(name, birth, rank, death="", updated="", estimate="", lat="41.9", lon="12.5", domain="Leadership",
        occupation="politician", citizenship="Roman_Empire"):
    return dict(zip(FIELDS, [name, birth, death, updated, estimate, lat, lon, rank, domain, occupation,
                             citizenship]))


ROWS = [
    row("Julius_Caesar", "-100", "40", death="-44"),
    row("Socrates", "-470", "60", death="-399", lat="37.95", lon="23.75", domain="Culture",
        occupation="philosopher", citizenship="Greece"),
    row("Elizabeth_II", "1926", "500", death="", updated="2022", estimate="1995.8", lat="51.5", lon="-0.15",
        domain="Leadership", occupation="monarch", citizenship="United_Kingdom"),
    row("Still_Alive", "1961", "900", domain="Sports/Games", occupation="_footballer", citizenship="Missing"),
    row("Old_Unknown_Death", "1700", "300000", estimate="1765.4", domain="Missing"),
    row("No_Place", "1500", "10", lat="", lon=""),
    row("Bad�Name", "1500", "10"),
    row("Bad_Place", "1500", "10", lat="95"),
    row("Year_Zero", "0", "5000", death="40"),
    row("Death_Before_Birth", "1800", "70000", death="1700"),
]


class ConvertPeople(unittest.TestCase):
    def test_helpers(self):
        self.assertEqual([cn.size_of(r) for r in (1, 1000, 1001, 10000, 50000, 200000, 200001)],
                         [4, 4, 3, 3, 2, 1, 0])
        self.assertEqual([cn.quota(c) for c in (-500, 1400, 1500, 1700, 1800, 1900)], [400, 400, 1000, 1000, 3000, 6000])
        self.assertEqual(cn.year("1995.8"), 1995)
        self.assertEqual(cn.year("-0.5"), -1)
        self.assertEqual(cn.year("0"), -1)
        self.assertIsNone(cn.year("nan"))
        self.assertIsNone(cn.year(""))
        self.assertEqual(cn.text(" _reine_d'Égypte "), "reine d'Égypte")

    def test_convert(self):
        _, linger, cats, points = dated_points.decode(cn.convert(ROWS))
        self.assertEqual((linger, cats), (0, cn.CATEGORIES))
        got = [(p["name"], p["from"], p["to"], cats[p["category"]], p["size"], p["info"]) for p in points]
        self.assertEqual(got, [
            ("Socrates", -470, -399, "Culture", 4, "philosopher · Greece"),
            ("Julius Caesar", -100, -44, "Leadership", 4, "politician · Roman Empire"),
            ("Year Zero", -1, 40, "Leadership", 3, "politician · Roman Empire"),
            # The estimate serves only people born before LIVING_FROM.
            ("Old Unknown Death", 1700, 1765, "Other", 0, "politician · Roman Empire"),
            ("Death Before Birth", 1800, 1800, "Leadership", 1, "politician · Roman Empire"),
            ("Elizabeth II", 1926, 2022, "Leadership", 4, "monarch · United Kingdom"),
            ("Still Alive", 1961, cn.LAST_YEAR, "Sports and games", 4, "footballer"),
        ])

    def test_quota_keeps_the_most_visible(self):
        rows = [row(f"P{i}", "1450", str(1000 - i)) for i in range(500)]
        _, _, _, points = dated_points.decode(cn.convert(rows))
        self.assertEqual(len(points), cn.quota(1400))
        self.assertEqual(min(int(p["name"][1:]) for p in points), 100, "ranks 501 to 900 kept")

    def test_read_gzip_with_bad_bytes(self):
        out = io.StringIO()
        w = csv.DictWriter(out, FIELDS)
        w.writeheader()
        w.writerow(row("Ok", "1500", "10"))
        raw = out.getvalue().encode("utf-8").replace(b"Ok", b"Ok\xc3")
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "x.csv.gz")
            with gzip.open(path, "wb") as f:
                f.write(raw)
            rows = list(cn.read(path))
        self.assertEqual(len(rows), 1)
        self.assertIsNone(cn.person(rows[0]), "a name that does not decode is left out")


if __name__ == "__main__":
    unittest.main()
