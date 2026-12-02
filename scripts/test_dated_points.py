#!/usr/bin/env python3
"""Tests for dated_points.py. `--write-fixture` rewrites
scripts/testdata/tiny_dated.tsv, which src/dated.rs also parses."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import dated_points as dp  # noqa: E402

FIXTURE = Path(__file__).parent / "testdata" / "tiny_dated.tsv"


def p(name, lat, lon, start, end, cat=0, size=0, info=""):
    return {"name": name, "lat": lat, "lon": lon, "from": start, "to": end,
            "category": cat, "size": size, "info": info}


# Rome twice (two records, one search entry), a single-year battle in
# 10 BCE (lingers across the missing year 0), the seam both ways, a pole.
POINTS = [
    p("Rome", 41.9, 12.5, -753, 476, 0, 4, "Capital"),
    p("Rome", 41.9, 12.5, 1000, 2024, 0, 3),
    p("Battle", 40.0, 10.0, -10, -10, 1, 1),
    p("East seam", 0.0, 180.0, -100, 100, 0, 2),
    p("West seam", 0.0, -180.0, -100, 100, 0, 2),
    p("Pole", -90.0, 0.0, -100, 100, 0, 1),
]


def tiny():
    return dp.encode("Tiny places", 25, ["City", "Battle"], POINTS)


class DatedPointsTest(unittest.TestCase):
    def test_round_trip(self):
        title, linger, cats, points = dp.decode(tiny())
        self.assertEqual((title, linger, cats), ("Tiny places", 25, ["City", "Battle"]))
        self.assertEqual(points, POINTS)

    def test_fixture_is_current(self):
        self.assertEqual(FIXTURE.read_bytes(), tiny(), "run with --write-fixture")

    def test_coordinates_are_short(self):
        data = dp.encode("x", 0, ["a"], [p("n", -0.00001, 12.345678, 5, 5)])
        self.assertIn(b"P\tn\t0\t12.3457\t5\t5\t0\t0\t\n", data)

    def test_encode_refuses_what_the_app_would_skip(self):
        for bad in [
            p("", 0, 0, 1, 1),
            p("n", 91, 0, 1, 1),
            p("n", 0, 180.5, 1, 1),
            p("n", float("nan"), 0, 1, 1),
            p("n", 0, float("inf"), 1, 1),
            p("n", 0, 0, 0, 1),
            p("n", 0, 0, 5, 1),
            p("n", 0, 0, -200000, 1),
            p("n", 0, 0, 1, 1, cat=1),
            p("n", 0, 0, 1, 1, size=5),
            p("n\tm", 0, 0, 1, 1),
            p("n", 0, 0, 1, 1, info="a\nb"),
        ]:
            with self.assertRaises(dp.Bad, msg=bad):
                dp.encode("x", 0, ["a"], [bad])
        for linger in (-1, 1001, 1.5):
            with self.assertRaises(dp.Bad):
                dp.encode("x", linger, ["a"], [])
        with self.assertRaises(dp.Bad):
            dp.encode("x", 0, [], [])

    def test_decode_is_strict(self):
        good = tiny()
        for bad in [
            good[:-1],
            b"MAPSDATED2" + good[10:],
            good.replace(b"T\tTiny places\t25", b"T\tTiny places\tx"),
            good.replace(b"\t4\tCapital", b"\t9\tCapital"),
            good + b"P\tn\t0\t0\t1\t1\t0\t0\n",
            good + b"C\tlate\n",
            good + b"junk\n",
            b"MAPSDATED1\nT\tx\t0\nC\ta\n",
            "MAPSDATED1\nT\tx\t0\nC\ta\nP\tn\t0\t0\t1\t1\t0\t0\t\xe9\n".encode("latin-1"),
        ]:
            with self.assertRaises(dp.Bad, msg=bad[-40:]):
                dp.decode(bad)


if __name__ == "__main__":
    if "--write-fixture" in sys.argv:
        FIXTURE.write_bytes(tiny())
        print(f"wrote {FIXTURE}")
    else:
        unittest.main()
