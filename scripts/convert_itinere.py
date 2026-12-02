#!/usr/bin/env python3
"""Build assets/data/lines_roman_roads.bin, the historical map's Roman roads,
from Itiner-e (de Soto, Pažout, Brughmans et al. 2025, CC BY 4.0), pinned
in data-sources.lock.json as `itinere-2024-v13`.

The GeoJSON is in World Mercator on the WGS84 ellipsoid (EPSG:3395, as its
"crs" says), not in degrees; `unproject` inverts it.

The output is a HIST file of lines (scripts/hist_format.py, version 2,
kind 1) in calendar years: one record per road segment, its parts
simplified (Douglas-Peucker, TOLERANCE degrees) and kept to 3 decimals.
- Years: Itiner-e describes the network around 150 CE, and dates only
  about 3% of its segments. A segment shows from its lower date (else
  DEFAULT_FROM) to its upper date (else DEFAULT_TO, or its lower date if
  that is later); year 0 counts as 1 CE.
- Tag (the style, dated_lines::CATALOG "romanroads"): 1 main road, 2
  secondary road, 3 hypothetical (either type).
- The name is the segment's ("Tingi-Tamuda"), the label point its first
  point.

Stdlib only; the output is deterministic.

    python3 scripts/convert_itinere.py               # fetch the pinned file, then convert
    python3 scripts/convert_itinere.py itinere_roads.geojson
"""
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hist_format as hf  # noqa: E402
from convert_cliopatria import simplify  # noqa: E402

SOURCE = "itinere-2024-v13"
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "lines_roman_roads.bin")
DIGITS = 3  # 0.001 degree, about 110 m
TOLERANCE = 0.004  # degrees, about 450 m
DEFAULT_FROM = 50
DEFAULT_TO = 400
UNKNOWN = 9999
MAIN, SECONDARY, HYPOTHETICAL = 1, 2, 3
CRS = "urn:ogc:def:crs:EPSG::3395"
A = 6378137.0  # WGS84 semi-major axis, m
E = math.sqrt(0.00669437999014)  # WGS84 first eccentricity


def project(lon, lat):
    """EPSG:3395 metres from degrees (the forward map, for tests)."""
    phi = math.radians(lat)
    s = E * math.sin(phi)
    y = A * math.log(math.tan(math.pi / 4 + phi / 2) * ((1 - s) / (1 + s)) ** (E / 2))
    return A * math.radians(lon), y


def unproject(x, y):
    """Degrees (lon, lat) from EPSG:3395 metres, by fixed-point iteration
    (converges to 1e-12 rad within a few steps)."""
    t = math.exp(-y / A)
    phi = math.pi / 2 - 2 * math.atan(t)
    for _ in range(20):
        s = E * math.sin(phi)
        nxt = math.pi / 2 - 2 * math.atan(t * ((1 - s) / (1 + s)) ** (E / 2))
        if abs(nxt - phi) < 1e-13:
            phi = nxt
            break
        phi = nxt
    return math.degrees(x / A), math.degrees(phi)


def year(v):
    """A year from Itiner-e's float, None for unknown; 0 becomes 1."""
    if v is None:
        return None
    y = int(round(float(v)))
    if y == UNKNOWN:
        return None
    return y or 1


def span(props):
    lo, hi = year(props.get("Lower_Date")), year(props.get("Upper_Date"))
    start = lo if lo is not None else DEFAULT_FROM
    end = hi if hi is not None else max(DEFAULT_TO, start)
    if start > end:
        start, end = end, start
    return start, end


def tag(props):
    if (props.get("Segment_s") or "").strip() == "Hypothetical":
        return HYPOTHETICAL
    return MAIN if (props.get("Type") or "").strip() == "Main Road" else SECONDARY


def parts(geom):
    """The geometry's polylines as (lon, lat) lists, simplified, without
    repeated points; parts of fewer than 2 points go."""
    if not geom:
        return []
    if geom["type"] == "LineString":
        lines = [geom["coordinates"]]
    elif geom["type"] == "MultiLineString":
        lines = geom["coordinates"]
    else:
        return []
    out = []
    k = 10 ** DIGITS
    for line in lines:
        pts = [unproject(float(p[0]), float(p[1])) for p in line]
        pts = simplify(pts, TOLERANCE)
        q = []
        for x, y in pts:
            r = (round(x * k) / k, round(y * k) / k)
            if not q or q[-1] != r:
                q.append(r)
        if len(q) >= 2:
            out.append(q)
    return out


def convert(collection):
    crs = ((collection.get("crs") or {}).get("properties") or {}).get("name")
    if crs != CRS:
        raise ValueError(f"expected {CRS}, got {crs}")
    features = collection["features"]
    names, name_index, geoms, records = [], {}, [], []
    for f in features:
        props = f.get("properties") or {}
        lines = parts(f.get("geometry"))
        if not lines:
            continue
        name = (props.get("Name") or "").strip() or "Roman road"
        if name not in name_index:
            name_index[name] = len(names)
            names.append(name)
        start, end = span(props)
        records.append((name_index[name], start, end, len(geoms), lines[0][0], tag(props)))
        geoms.append(lines)
    return hf.encode(hf.SCALE_YEARS, DIGITS, names, geoms, records, kind=hf.KIND_LINES)


def main(argv):
    if argv:
        src = argv[0]
    else:
        import data_sources

        src = data_sources.fetch(SOURCE)
    with open(src, encoding="utf-8") as f:
        data = convert(json.load(f))
    with open(OUT, "wb") as f:
        f.write(data)
    print(f"wrote {OUT}: {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
