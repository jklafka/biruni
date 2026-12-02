#!/usr/bin/env python3
"""Build assets/data/points_pleiades.tsv, the historical map's ancient
places, from the Pleiades gazetteer (CC BY 3.0; GIS tables of release
v4.1, pinned in data-sources.lock.json as `pleiades-v41-*`). Format:
dated_points.py.

- A place is kept when it has a representative point that means it:
  "precise"; "rough" with a bounding box at most ROUGH_MAX_DEG across (a
  city's outline rather than a region's); or "rough" and well known (size
  3 and up, below: Roma's box spans 2 degrees for one outlying location),
  and years (below), and one of its place types is in
  CATEGORY_TYPES (natural features, regions, peoples, modern settlements
  and unlabeled or unlocated places are left out). Places with a type in
  LINES (roads, rivers, canals, aqueducts, frontier walls) are left out
  even if they have another: one dot would misplace them, and the Roman
  roads have their own layer. Its category is the
  first of CATEGORIES that one of its types belongs to.
- Years: from the earliest `year_after_which` to the latest
  `year_before_which` of its point and polygon locations and its names
  (Pleiades' time periods, so "Roman" is 30 BCE to 300), clamped to
  EARLIEST..LATEST. Attestations from MODERN on (Pleiades' "Modern"
  period, 1700 to 2100, which gives places their modern names) are left
  out, so Roma is an ancient place, not a city of today.
- Size 0 to 4 from the number of Pleiades connections to or from the
  place (CONNECTIONS): Roma has 546, most places none, so the well-known
  places keep their names zoomed out and win when there are too many.
- The details line has the place types, as Pleiades words them.

Stdlib only, deterministic.

    python3 scripts/convert_pleiades.py          # fetch the pinned files, then convert
    python3 scripts/convert_pleiades.py PLACES POINTS POLYGONS NAMES PLACES_PLACE_TYPES PLACE_TYPES CONNECTIONS [OUT]
"""
import csv
import io
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402

SOURCES = ["pleiades-v41-places", "pleiades-v41-location-points", "pleiades-v41-location-polygons",
           "pleiades-v41-names", "pleiades-v41-places-place-types", "pleiades-v41-place-types",
           "pleiades-v41-connections"]
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "points_pleiades.tsv")
TITLE = "Ancient places (Pleiades)"
EARLIEST, LATEST = -10_000, 2024
MODERN = 1700
ROUGH_MAX_DEG = 0.25
# Smallest connection count of size 1, 2, 3 and 4.
CONNECTIONS = [1, 3, 8, 20]
CATEGORIES = [
    ("Settlement", "settlement urban vicus fortified-settlement deme-attic tell"),
    ("Military", "fort fort-2 fortlet fort-group military-installation-or-camp-temporary tower-defensive "
                 "castle citadel hillfort city-wall wall-2 earthwork"),
    ("Religious", "sanctuary temple temple-2 church church-2 shrine monastery abbey abbey-church mosque "
                  "synagogue ziggurat"),
    ("Burial", "cemetery tomb tumulus pyramid cairn"),
    ("Villa or estate", "villa estate townhouse palace palace-complex"),
    ("Road, port or waterworks", "station bridge port harbor anchorage lighthouse milestone dam causeway "
                                 "tunnel cistern reservoir fountain"),
    ("Mine or quarry", "mine mine-2 quarry quarry-group production ceramicproduction metalworking "
                       "salt-pan-salina"),
    ("Monument or public building", "amphitheatre theatre odeon circus stadion bath forum agora gymnasium "
                                    "arch monument acropolis basilica plaza stoa city-gate building "
                                    "architecturalcomplex archaeological-site ruin nuraghe treasury "
                                    "ekklesiasterion piscina-roman taberna-shop"),
]
LINES = {"road", "river", "canal", "aqueduct", "frontier-system-limes", "defensive-wall"}
CATEGORY_OF = {t: i for i, (_, types) in enumerate(CATEGORIES) for t in types.split()}


def table(text):
    csv.field_size_limit(1 << 30)
    return list(csv.DictReader(io.StringIO(text.lstrip("﻿"))))


def year(s):
    """A Pleiades year (no year 0) clamped to EARLIEST..LATEST; None if empty."""
    s = (s or "").strip()
    if not s:
        return None
    y = max(EARLIEST, min(LATEST, int(float(s))))
    return y or 1


def bbox_extent(wkt):
    """The larger side, in degrees, of a WKT polygon's bounding box; inf
    if it has no coordinates."""
    nums = []
    for tok in wkt.replace("(", " ").replace(")", " ").replace(",", " ").split()[1:]:
        try:
            nums.append(float(tok))
        except ValueError:
            return math.inf
    xs, ys = nums[0::2], nums[1::2]
    if not xs or len(xs) != len(ys):
        return math.inf
    return max(max(xs) - min(xs), max(ys) - min(ys))


def size_of(n):
    return sum(n >= c for c in CONNECTIONS)


def place_id(uri):
    return uri.rstrip("/").rsplit("/", 1)[-1]


def convert(places_csv, points_csv, polygons_csv, names_csv, place_types_csv, types_csv, connections_csv):
    spans = {}
    for loc in table(points_csv) + table(polygons_csv) + table(names_csv):
        a, b = year(loc["year_after_which"]), year(loc["year_before_which"])
        if a is None or b is None or a >= MODERN:
            continue
        a, b = min(a, b), max(a, b)
        s = spans.get(loc["place_id"])
        spans[loc["place_id"]] = (min(a, s[0]), max(b, s[1])) if s else (a, b)
    types = {}
    for r in table(place_types_csv):
        types.setdefault(r["place_id"], []).append(r["place_type"])
    terms = {r["key"]: r["term"] for r in table(types_csv)}
    degree = {}
    for c in table(connections_csv):
        for pid in (c["place_id"], place_id(c["connects_to"])):
            degree[pid] = degree.get(pid, 0) + 1
    points = []
    for p in table(places_csv):
        pid = p["id"]
        if pid not in spans:
            continue
        size = size_of(degree.get(pid, 0))
        if (p["location_precision"] != "precise" and size < 3
                and bbox_extent(p["bounding_box_wkt"]) > ROUGH_MAX_DEG):
            continue
        if LINES & set(types.get(pid, [])):
            continue
        cats = [CATEGORY_OF[t] for t in types.get(pid, []) if t in CATEGORY_OF]
        name = " ".join(p["title"].split())
        if not cats or not name:
            continue
        try:
            lat, lon = float(p["representative_latitude"]), float(p["representative_longitude"])
        except ValueError:
            continue
        if not (math.isfinite(lat) and math.isfinite(lon) and abs(lat) <= 90 and abs(lon) <= 180):
            continue
        kinds = []
        for t in types[pid]:
            term = terms.get(t, t.replace("-", " "))
            if term not in kinds:
                kinds.append(term)
        start, end = spans[pid]
        points.append({"name": name, "lat": lat, "lon": lon, "from": start, "to": end,
                       "category": min(cats), "size": size,
                       "info": ", ".join(kinds), "_id": int(pid) if pid.isdigit() else 0})
    points.sort(key=lambda q: (q["from"], -q["size"], q["name"], q["_id"]))
    for q in points:
        del q["_id"]
    return dated_points.encode(TITLE, 0, [c for c, _ in CATEGORIES], points)


def main(argv):
    if len(argv) >= len(SOURCES):
        paths, out = argv[: len(SOURCES)], (argv[len(SOURCES)] if len(argv) > len(SOURCES) else OUT)
    else:
        import data_sources

        paths, out = [data_sources.fetch(n) for n in SOURCES], OUT
    texts = []
    for p in paths:
        with open(p, encoding="utf-8", newline="") as f:
            texts.append(f.read())
    data = convert(*texts)
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
