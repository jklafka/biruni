#!/usr/bin/env python3
"""Build two dated line files of the historical map from the Ancient World
Mapping Center's geodata (github.com/AWMC/geodata, ODbL 1.0, so their own
files), pinned in data-sources.lock.json as `awmc-*`:

- assets/data/lines_awmc_works.bin: aqueducts, canals and walls. Tag 1
  aqueduct, 2 canal, 3 wall (dated_lines::CATALOG "waterworks").
- assets/data/lines_roman_provinces.bin: the borders between Roman
  provinces. Tag 1 the provinces of 200 CE, shown PROVINCES_200 (from
  Trajan's conquests to Diocletian's reform); tag 2 after Diocletian,
  shown PROVINCES_LATE (dated_lines::CATALOG "provinces").

Years of the works come from the Barrington Atlas periods AWMC marks
(PERIODS: the Archaic, Classical, Hellenistic, Roman and Late Antique
columns, or a `timeperiod` of their letters A C H R L): a work shows from
the start of its first period to the end of its last. One marked with no
period, or as multi-period, shows UNDATED (the Roman and Late Antique
periods, when most were built and used).

Both are HIST files of lines (scripts/hist_format.py, version 2, kind 1),
simplified (Douglas-Peucker, TOLERANCE degrees) and kept to DIGITS
decimals. Stdlib only; the output is deterministic.

    python3 scripts/convert_awmc.py              # fetch the pinned files, then convert
    python3 scripts/convert_awmc.py DIR          # aqueducts.geojson, canals.geojson, ... in DIR
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hist_format as hf  # noqa: E402
from convert_cliopatria import simplify  # noqa: E402

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data")
OUT_WORKS = os.path.join(DATA, "lines_awmc_works.bin")
OUT_PROVINCES = os.path.join(DATA, "lines_roman_provinces.bin")
# Source name in data-sources.lock.json and file name in a directory.
SOURCES = {
    "aqueducts": ("awmc-aqueducts", "aqueducts.geojson"),
    "canals": ("awmc-canals", "canals.geojson"),
    "walls": ("awmc-walls", "walls.geojson"),
    "provinces-200": ("awmc-provinces-200", "roman_empire_ce_200_provinces.geojson"),
    "provinces-diocletian": ("awmc-provinces-diocletian", "roman_empire_provinces_post_diocletian.geojson"),
}
DIGITS = 3
TOLERANCE = 0.004
CRS = "urn:ogc:def:crs:OGC:1.3:CRS84"
# The Barrington Atlas periods, calendar years (no year 0).
PERIODS = {"A": (-750, -550), "C": (-550, -330), "H": (-330, -30), "R": (-30, 300), "L": (300, 640)}
COLUMNS = {"Archaic": "A", "Classical": "C", "Hellenisti": "H", "Roman": "R", "Late_Antiq": "L"}
UNDATED = (-30, 640)
PROVINCES_200 = (117, 283)
PROVINCES_LATE = (284, 400)
AQUEDUCT, CANAL, WALL = 1, 2, 3
KIND_NAMES = {AQUEDUCT: "Aqueduct", CANAL: "Canal", WALL: "Wall"}


def periods(props):
    """The Barrington period letters a feature is marked with."""
    letters = {c for col, c in COLUMNS.items() if str(props.get(col) or "").strip() == "1"}
    letters |= {c for c in str(props.get("timeperiod") or "").upper() if c in PERIODS}
    return letters


def span(props):
    p = periods(props)
    if not p:
        return UNDATED
    return min(PERIODS[c][0] for c in p), max(PERIODS[c][1] for c in p)


def name_of(props, kind):
    n = props.get("en_name") or props.get("Name") or props.get("known")
    n = n.strip().replace("_", " ") if isinstance(n, str) else ""
    return n or KIND_NAMES[kind]


def parts(geom):
    """The geometry's polylines as (lon, lat) lists, simplified and rounded,
    without repeated points; parts of fewer than 2 points go."""
    if not geom:
        return []
    coords = geom.get("coordinates") or []
    if geom.get("type") == "LineString":
        lines = [coords]
    elif geom.get("type") == "MultiLineString":
        lines = coords
    else:
        return []
    k = 10**DIGITS
    out = []
    for line in lines:
        pts = [(float(p[0]), float(p[1])) for p in line]
        if any(not (abs(x) <= 180 and abs(y) <= 90) for x, y in pts):
            raise ValueError("coordinates outside lon/lat: not CRS84?")
        q = []
        for x, y in simplify(pts, TOLERANCE):
            r = (round(x * k) / k, round(y * k) / k)
            if not q or q[-1] != r:
                q.append(r)
        if len(q) >= 2:
            out.append(q)
    return out


def check_crs(collection):
    crs = ((collection.get("crs") or {}).get("properties") or {}).get("name")
    if crs not in (None, CRS):
        raise ValueError(f"expected {CRS}, got {crs}")
    return collection["features"]


def encode(entries):
    """entries: [(name, from, to, tag, lines)] -> a HIST file of lines."""
    names, name_index, geoms, records = [], {}, [], []
    for name, start, end, tag, lines in entries:
        if name not in name_index:
            name_index[name] = len(names)
            names.append(name)
        records.append((name_index[name], start, end, len(geoms), lines[0][0], tag))
        geoms.append(lines)
    return hf.encode(hf.SCALE_YEARS, DIGITS, names, geoms, records, kind=hf.KIND_LINES)


def works(collections):
    """collections: {"aqueducts": GeoJSON, "canals": ..., "walls": ...}."""
    entries = []
    for key, kind in (("aqueducts", AQUEDUCT), ("canals", CANAL), ("walls", WALL)):
        for f in check_crs(collections[key]):
            props = f.get("properties") or {}
            lines = parts(f.get("geometry"))
            if lines:
                entries.append((name_of(props, kind), *span(props), kind, lines))
    return encode(entries)


def provinces(collections):
    entries = []
    for key, tag, (start, end), name in (
        ("provinces-200", 1, PROVINCES_200, "Provincial border, 200 CE"),
        ("provinces-diocletian", 2, PROVINCES_LATE, "Provincial border after Diocletian"),
    ):
        for f in check_crs(collections[key]):
            lines = parts(f.get("geometry"))
            if lines:
                entries.append((name, start, end, tag, lines))
    return encode(entries)


def main(argv):
    if argv:
        paths = {k: os.path.join(argv[0], f) for k, (_, f) in SOURCES.items()}
    else:
        import data_sources

        paths = {k: data_sources.fetch(s) for k, (s, _) in SOURCES.items()}
    collections = {}
    for k, p in paths.items():
        with open(p, encoding="utf-8") as f:
            collections[k] = json.load(f)
    for out, data in ((OUT_WORKS, works(collections)), (OUT_PROVINCES, provinces(collections))):
        with open(out, "wb") as f:
            f.write(data)
        print(f"wrote {out}: {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
