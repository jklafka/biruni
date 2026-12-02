#!/usr/bin/env python3
"""Build assets/data/lines_ship_tracks.bin, the historical map's ship
tracks of the age of sail, from the daily logbook positions of CLIWOC 2.1
(1662 to 1855; CC BY 3.0 on PANGAEA) as packed by "CLIWOC Slim and Routes"
(Ivan Ivanov, figshare, CC BY 4.0), pinned in data-sources.lock.json as
`cliwoc-slim-v1`: a GeoPackage, read with sqlite3.

The output is a HIST file of lines (scripts/hist_format.py, version 2,
kind 1) in calendar years: one record per voyage.
- A voyage is a logbook's positions in date order, split where the log
  is silent for more than GAP_DAYS.
- Its line breaks where a ship would have sailed over MAX_KM_PER_DAY
  (a misread position: the point between two breaks is left out if it is
  alone) and where it crosses the 180th meridian, then is simplified
  (Douglas-Peucker, TOLERANCE degrees) and kept to DIGITS decimals.
- Years: from the voyage's first year to its last plus LINGER, so the
  tracks of a few years build up as the years play.
- Tag (the style, dated_lines::CATALOG "ships"): the logbook's nation,
  1 Dutch, 2 British, 3 Spanish, 4 French, 5 other.
- The name is "<nation> voyage, <first date>", the label point its first
  position.

Stdlib only; the output is deterministic.

    python3 scripts/convert_cliwoc.py                 # fetch the pinned file, then convert
    python3 scripts/convert_cliwoc.py cliwoc_slim.geopackage [OUT]
"""
import datetime
import math
import os
import sqlite3
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hist_format as hf  # noqa: E402
from convert_cliopatria import simplify  # noqa: E402

SOURCE = "cliwoc-slim-v1"
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "lines_ship_tracks.bin")
DIGITS = 2  # 0.01 degree, about 1 km
TOLERANCE = 0.05  # degrees
GAP_DAYS = 30
MAX_KM_PER_DAY = 500
LINGER = 4
NATIONS = {"NL": (1, "Dutch"), "UK": (2, "British"), "ES": (3, "Spanish"), "FR": (4, "French")}
OTHER = {"DE": "German", "DK": "Danish", "SE": "Swedish", "US": "American"}
EARTH_KM = 6371.0


def nation(code):
    """(tag, adjective) of a CLIWOC country code."""
    if code in NATIONS:
        return NATIONS[code]
    return 5, OTHER.get(code, "Other")


def km(a, b):
    """Great-circle distance between (lon, lat) points."""
    (lon1, lat1), (lon2, lat2) = a, b
    p1, p2 = math.radians(lat1), math.radians(lat2)
    h = math.sin((p2 - p1) / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(math.radians(lon2 - lon1) / 2) ** 2
    return 2 * EARTH_KM * math.asin(min(1.0, math.sqrt(h)))


def day(y, m, d):
    """Days since 0001-01-01 of a log date, or None if it is not one."""
    try:
        return datetime.date(y, m, d).toordinal()
    except (TypeError, ValueError):
        return None


def voyages(fixes):
    """Split one logbook's (day, lon, lat) fixes, in date order, at silences
    of over GAP_DAYS."""
    out = []
    for f in fixes:
        if out and f[0] - out[-1][-1][0] <= GAP_DAYS:
            out[-1].append(f)
        else:
            out.append([f])
    return out


def track(fixes):
    """The voyage's polylines: broken at impossible runs and at the 180th
    meridian, simplified, rounded, of 2 points or more."""
    runs = [[fixes[0]]]
    for f in fixes[1:]:
        prev = runs[-1][-1]
        days = max(1, f[0] - prev[0])
        if km(prev[1:], f[1:]) > MAX_KM_PER_DAY * days or abs(f[1] - prev[1]) > 180:
            runs.append([f])
        else:
            runs[-1].append(f)
    k = 10 ** DIGITS
    out = []
    for run in runs:
        pts = simplify([(lon, lat) for _, lon, lat in run], TOLERANCE)
        q = []
        for lon, lat in pts:
            r = (round(lon * k) / k, round(lat * k) / k)
            if not q or q[-1] != r:
                q.append(r)
        if len(q) >= 2:
            out.append(q)
    return out


def read(path):
    """{logbook ID: (country code, [(day, lon, lat)] in date order)}."""
    con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        rows = con.execute(
            "SELECT ID, C1, YR, MO, DY, HR, longitude, latitude, fid FROM cliwoc_slim ORDER BY ID, YR, MO, DY, HR, fid"
        ).fetchall()
    finally:
        con.close()
    books = {}
    for log, code, y, m, d, _hr, lon, lat, _fid in rows:
        t = day(y, m, d)
        if t is None or lon is None or lat is None or not (abs(lat) <= 90 and abs(lon) <= 180):
            continue
        books.setdefault(log, ((code or "").strip(), []))[1].append((t, float(lon), float(lat)))
    return books


def convert(books):
    names, name_index, geoms, records = [], {}, [], []
    voyage_list = []
    for log in sorted(books):
        code, fixes = books[log]
        tag, adjective = nation(code)
        for v in voyages(fixes):
            lines = track(v)
            if lines:
                voyage_list.append((v[0][0], log, tag, adjective, v[-1][0], lines))
    for start, _log, tag, adjective, end, lines in sorted(voyage_list, key=lambda v: v[:2]):
        first, last = datetime.date.fromordinal(start), datetime.date.fromordinal(end)
        name = f"{adjective} voyage, {first.isoformat()}"
        if name not in name_index:
            name_index[name] = len(names)
            names.append(name)
        records.append((name_index[name], first.year, last.year + LINGER, len(geoms), lines[0][0], tag))
        geoms.append(lines)
    return hf.encode(hf.SCALE_YEARS, DIGITS, names, geoms, records, kind=hf.KIND_LINES)


def main(argv):
    if argv:
        src, out = argv[0], (argv[1] if len(argv) > 1 else OUT)
    else:
        import data_sources

        src, out = data_sources.fetch(SOURCE), OUT
    data = convert(read(src))
    with open(out, "wb") as f:
        f.write(data)
    print(f"wrote {out}: {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
