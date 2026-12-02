#!/usr/bin/env python3
"""Build assets/data/points_radiocarbon.tsv, the historical map's
radiocarbon-dated archaeological sites, from p3k14c (Bird et al. 2022,
Scientific Data 9:27; data CC0), calibrated with IntCal20 (Reimer et al.
2020). Pinned in data-sources.lock.json as `p3k14c-2025-07` and
`intcal20`. Format: dated_points.py.

- Calibration: a date (age, error, in 14C years BP) covers every calendar
  age (cal BP, 1950 - year) where the IntCal20 curve lies within
  SIGMAS * sqrt(error^2 + curve sigma^2) of the measured age: the 2-sigma
  span of the intercepts, a little wider than a full calibration's 95%
  range. IntCal20 serves every date (no SHCal20 for the southern
  hemisphere, no marine reservoir for shells: tens to hundreds of years).
  Dates the curve does not reach are left out.
- Places: LocAccuracy 0 (only a country) is left out. Accuracy 1 is a
  province or, in the US, a county centroid (blurred on purpose to protect
  sites), shared by many sites, so those dates are grouped by position as
  one "area"; accuracy 2 and 3 (within 500 m, exact) are grouped by site
  name and position.
- Phases: a group's dates, in order, split where the next starts more
  than GAP years after all before it have ended; each phase is a point
  from its earliest to its latest calibrated year. Only phases reaching
  FIRST_YEAR (where the historical map's slider begins) or later are kept.
- Size 0 to 4 from the phase's number of dates (DATES). Areas are named
  after their most common province and country.

Stdlib only, deterministic.

    python3 scripts/convert_p3k14c.py              # fetch the pinned files, then convert
    python3 scripts/convert_p3k14c.py P3K14C.csv INTCAL20.14c [OUT]
"""
import csv
import io
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402

SOURCES = ["p3k14c-2025-07", "intcal20"]
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "points_radiocarbon.tsv")
TITLE = "Radiocarbon-dated sites (p3k14c)"
CATEGORIES = ["Site", "Area (province or county)"]
SIGMAS = 2.0
GAP = 500
FIRST_YEAR = -3399
BIN = 50  # 14C years per curve bucket
# Smallest number of dates of size 1, 2, 3 and 4.
DATES = [2, 4, 10, 30]


class Curve:
    """IntCal20 rows (cal BP, 14C age, sigma), bucketed by 14C age."""

    def __init__(self, text):
        self.rows = []
        for line in text.splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            cal, c14, sig = (float(x) for x in line.split(",")[:3])
            self.rows.append((cal, c14, sig))
        if len(self.rows) < 100:
            raise ValueError("not a calibration curve")
        self.max_sig = max(r[2] for r in self.rows)
        self.bins = {}
        for r in self.rows:
            self.bins.setdefault(int(r[1] // BIN), []).append(r)

    def calibrate(self, age, err):
        """(oldest, youngest) cal BP of the date's 2-sigma intercepts, or
        None if the curve does not reach it."""
        reach = SIGMAS * math.hypot(err, self.max_sig)
        lo, hi = None, None
        for b in range(int((age - reach) // BIN), int((age + reach) // BIN) + 1):
            for cal, c14, sig in self.bins.get(b, ()):
                if abs(c14 - age) <= SIGMAS * math.hypot(err, sig):
                    lo = cal if lo is None else max(lo, cal)
                    hi = cal if hi is None else min(hi, cal)
        return None if lo is None else (lo, hi)


def year_of(cal_bp):
    """A calendar year (no year 0) from cal BP."""
    y = int(round(1950 - cal_bp))
    return y if y > 0 else y - 1


def size_of(n):
    return sum(n >= d for d in DATES)


def phases(spans):
    """Split (from, to) year spans into runs with gaps of at most GAP."""
    out = []
    for a, b in sorted(spans):
        if out and a - out[-1][1] <= GAP:
            out[-1][1] = max(out[-1][1], b)
            out[-1][2] += 1
        else:
            out.append([a, b, 1])
    return out


def clean(s):
    return " ".join((s or "").replace("\t", " ").split())


def convert(p3k_text, curve_text):
    curve = Curve(curve_text)
    groups = {}
    for r in csv.DictReader(io.StringIO(p3k_text.lstrip("﻿"))):
        acc = (r.get("LocAccuracy") or "").strip()
        if acc not in ("1", "2", "3"):
            continue
        try:
            lat, lon = float(r["Lat"]), float(r["Long"])
            age, err = float(r["Age"]), float(r["Error"] or 0)
        except (TypeError, ValueError):
            continue
        if not (math.isfinite(lat) and math.isfinite(lon) and abs(lat) <= 90 and abs(lon) <= 180):
            continue
        if not (math.isfinite(age) and math.isfinite(err)) or err < 0:
            continue
        cal = curve.calibrate(age, err)
        if cal is None:
            continue
        span = (year_of(cal[0]), year_of(cal[1]))
        lat, lon = round(lat, 4), round(lon, 4)
        area = acc == "1"
        name = clean(r.get("SiteName")) or clean(r.get("SiteID"))
        key = (area, lat, lon) if area else (area, lat, lon, name.lower())
        g = groups.setdefault(key, {"spans": [], "names": set(), "where": {}})
        g["spans"].append(span)
        if name:
            g["names"].add(name)
        where = ", ".join(p for p in (clean(r.get("Province")), clean(r.get("Country"))) if p)
        if where:
            g["where"][where] = g["where"].get(where, 0) + 1
    points = []
    for key, g in groups.items():
        area, lat, lon = key[0], key[1], key[2]
        names = sorted(g["names"])
        # The most common "province, country" of the group's dates (the
        # longest, then the first, on a tie).
        where = max(sorted(g["where"]), key=lambda w: (g["where"][w], len(w)), default="")
        if area:
            name = where or "Unnamed area"
        else:
            name = names[0] if names else (where or "Unnamed site")
        for a, b, n in phases(g["spans"]):
            if b < FIRST_YEAR:
                continue
            info = ["1 date" if n == 1 else f"{n} dates"]
            if area:
                info.append(f"{len(names)} sites, blurred to the area" if len(names) != 1
                            else f"{names[0]}, blurred to the area")
            elif where and where != name:
                info.append(where)
            points.append({"name": name, "lat": lat, "lon": lon, "from": a, "to": b,
                           "category": 1 if area else 0, "size": size_of(n), "info": " · ".join(info)})
    points.sort(key=lambda p: (p["from"], -p["size"], p["name"], p["lat"], p["lon"]))
    return dated_points.encode(TITLE, 0, CATEGORIES, points)


def main(argv):
    if len(argv) >= 2:
        paths, out = argv[:2], (argv[2] if len(argv) > 2 else OUT)
    else:
        import data_sources

        paths, out = [data_sources.fetch(n) for n in SOURCES], OUT
    with open(paths[0], encoding="utf-8", errors="replace", newline="") as f:
        p3k = f.read()
    with open(paths[1], encoding="utf-8", newline="") as f:
        curve = f.read()
    data = convert(p3k, curve)
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
