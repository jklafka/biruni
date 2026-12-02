#!/usr/bin/env python3
"""Build assets/data/points_shipwrecks.tsv, the historical map's ancient
and medieval shipwrecks, from DARMC's Summary Geodatabase of Shipwrecks AD
1-1500, Status 2013 (McCormick et al., Harvard Dataverse
doi:10.7910/DVN/WG4E6Y, CC0), pinned in data-sources.lock.json as
`darmc-shipwrecks-2013`. Format: dated_points.py.

- Every wreck with a position and a date range shows across that range
  ("Start Date" to "End Date"); the 80 dated "0 to 0" (nothing known) and
  those with no dates are left out. The sheet writes 25 BCE as -25; a
  year 0 counts as 1 CE.
- Category from the main cargo ("Cargo 1"), CARGO.
- Size 1, or 0 for a wreck dated only to over VAGUE years.
- The details line has the cargoes, the date range and the depth.
Stdlib only, deterministic.

    python3 scripts/convert_darmc_shipwrecks.py               # fetch the pinned file, then convert
    python3 scripts/convert_darmc_shipwrecks.py WRECKS.xlsx [OUT]
"""
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402
from convert_seshat_languages import xlsx_rows  # noqa: E402

SOURCE = "darmc-shipwrecks-2013"
SHEET = "Shipwrecks 2013"
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "points_shipwrecks.tsv")
TITLE = "Shipwrecks (1 to 1500 CE)"
CATEGORIES = ["Amphoras", "Other pottery", "Stone and marble", "Metal and coins", "Other or unknown"]
CARGO = {
    "amphoras": 0, "amphora": 0,
    "ceramic": 1, "ceramics": 1, "tiles": 1, "roof tiles": 1, "dolia": 1, "lamps": 1, "tableware": 1,
    "stone": 2, "marble": 2, "granite": 2, "sculpture": 2,
    "metal": 3, "coins": 3, "cannon": 3, "weapons": 3, "church bell": 3,
}
VAGUE = 300


def number(s):
    try:
        v = float(str(s).strip())
    except ValueError:
        return None
    return v if math.isfinite(v) else None


def calendar(v):
    """A sheet year (-25 for 25 BCE) as a calendar year without year 0."""
    y = int(round(v))
    return y if y != 0 else 1


def year_text(y):
    return f"{-y} BCE" if y < 0 else f"{y} CE"


def span_text(a, b):
    """"300 to 100 BCE", "25 BCE to 50 CE", "200 to 400 CE" or "117 CE"."""
    if a == b:
        return year_text(a)
    if b < 0:
        return f"{-a} to {-b} BCE"
    if a < 0:
        return f"{year_text(a)} to {year_text(b)}"
    return f"{a} to {b} CE"


def wreck(r):
    """The dated point of a sheet row (a dict by header), or None."""
    name = " ".join((r.get("Name 1") or "").split())
    lat, lon = number(r.get("Latitude", "")), number(r.get("Longitude", ""))
    start, end = number(r.get("Start Date", "")), number(r.get("End Date", ""))
    if not name or lat is None or lon is None or abs(lat) > 90 or abs(lon) > 180:
        return None
    if start is None or end is None or (start == 0 and end == 0):
        return None
    a, b = calendar(min(start, end)), calendar(max(start, end))
    cargo = " ".join((r.get("Cargo 1") or "").split()).lower()
    cargoes = []
    for i in (1, 2, 3):
        c = " ".join((r.get(f"Cargo {i}") or "").split())
        if c and c.lower() not in ("nothing reported", "n", "no cargo found") and c.lower() not in cargoes:
            cargoes.append(c.lower())
    info = []
    if cargoes:
        info.append(", ".join(cargoes))
    info.append(span_text(a, b))
    depth = number(r.get("Depth", ""))
    if depth is not None and depth > 0:
        info.append(f"{depth:g} m deep")
    return {
        "name": name, "lat": lat, "lon": lon, "from": a, "to": b,
        "category": CARGO.get(cargo, 4), "size": 0 if b - a > VAGUE else 1,
        "info": " · ".join(info),
    }


def convert(rows):
    rows = list(rows)
    if not rows or "Start Date" not in rows[0] or "Latitude" not in rows[0]:
        raise ValueError("not the shipwreck sheet")
    head = rows[0]
    points = []
    for row in rows[1:]:
        p = wreck(dict(zip(head, row)))
        if p:
            points.append(p)
    points.sort(key=lambda p: (p["from"], p["to"], p["name"], p["lat"], p["lon"]))
    return dated_points.encode(TITLE, 0, CATEGORIES, points)


def main(argv):
    if argv:
        src, out = argv[0], (argv[1] if len(argv) > 1 else OUT)
    else:
        import data_sources

        src, out = data_sources.fetch(SOURCE), OUT
    data = convert(xlsx_rows(src, SHEET))
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
