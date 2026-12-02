#!/usr/bin/env python3
"""Build assets/data/points_cities.tsv, the historical map's cities with
their populations, from Reba, Reitsma and Seto (2016), "Spatializing 6,000
years of global urbanization from 3700 BC to AD 2000" (Scientific Data
3:160034; figshare, CC BY 4.0): Chandler's (2250 BCE to 1975) and
Modelski's (3700 BCE to 1000 CE, and 2000) urban populations, geocoded.
Pinned in data-sources.lock.json as `reba2016-chandler`,
`reba2016-modelski-ancient` and `reba2016-modelski-modern`. Format:
dated_points.py.

- The CSVs are Windows-1252, one row per city with a column per year
  (BC_2250 ... AD_1975). Empty and zero populations are no record.
- Rows of the three tables are one city when a name (City or one of
  OtherName's) matches within MATCH_DEG, or they lie within NEAR_DEG of
  each other. The first table's name and position win (Chandler, then
  Modelski's ancient, then modern), and so does its population for a year
  both give.
- Each record is a point from its year until the year before the city's
  next record, if that is at most MAX_GAP years later; else, and after the
  last record, for HOLD years. Nothing runs past LAST_YEAR.
- Size 0 to 4 from the population (SIZES); the details line has the
  population, its year and source, the other names ("also Constantinople,
  Byzantium"; for US cities OtherName holds the state, shown with the
  country and not used to match), the country and how sure the location
  is. The names are modern; the old ones are among the other names.

Stdlib only, deterministic.

    python3 scripts/convert_reba_cities.py                  # fetch the pinned files
    python3 scripts/convert_reba_cities.py CHANDLER ANCIENT MODERN [OUT]
"""
import csv
import io
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402

SOURCES = [("reba2016-chandler", "Chandler"), ("reba2016-modelski-ancient", "Modelski"),
           ("reba2016-modelski-modern", "Modelski")]
TITLE = "Cities and their populations"
CATEGORIES = ["City"]
MATCH_DEG = 1.0
NEAR_DEG = 0.05  # about 5 km
MAX_GAP = 300
HOLD = 50
LAST_YEAR = 2024
# Smallest population of size 1, 2, 3 and 4.
SIZES = [20_000, 50_000, 150_000, 500_000]
USA = "United States of America"
CERTAINTY = {"2": "location approximate", "3": "location uncertain"}
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "points_cities.tsv")


def year_of(column):
    """BC_2250 -> -2250, AD_1 -> 1; None for anything else."""
    era, _, n = column.partition("_")
    if era not in ("BC", "AD") or not n.isdigit() or int(n) == 0:
        return None
    return -int(n) if era == "BC" else int(n)


def size_of(pop):
    return sum(pop >= s for s in SIZES)


def rows(text):
    """(name, other names, country, lat, lon, certainty, {year: population})
    per row of one table."""
    r = csv.reader(io.StringIO(text))
    header = next(r)
    if header[:6] != ["City", "OtherName", "Country", "Latitude", "Longitude", "Certainty"]:
        raise ValueError(f"unexpected header {header[:6]}")
    years = [year_of(c) for c in header[6:]]
    if any(y is None for y in years):
        raise ValueError("unexpected year column")
    out = []
    for f in r:
        if not f or not f[0].strip():
            continue
        try:
            lat, lon = float(f[3]), float(f[4])
        except ValueError:
            continue
        if not (math.isfinite(lat) and math.isfinite(lon) and abs(lat) <= 90 and abs(lon) <= 180):
            continue
        pops = {}
        for y, v in zip(years, f[6:]):
            v = v.strip()
            if v:
                p = float(v)
                if p > 0:
                    pops[y] = int(round(p))
        others = [n.strip() for n in f[1].split(",") if n.strip()]
        out.append((f[0].strip(), others, f[2].strip(), lat, lon, f[5].strip(), pops))
    return out


class City:
    def __init__(self, name, others, country, lat, lon, certainty):
        self.name, self.others, self.country = name, others, country
        self.names = set()
        self.lat, self.lon, self.certainty = lat, lon, certainty
        self.records = {}  # year -> (population, source)

    def matches(self, names, lat, lon):
        d = max(abs(self.lat - lat), abs(self.lon - lon))
        return d <= NEAR_DEG or (d <= MATCH_DEG and bool(self.names & names))


def merge(tables):
    """Cities from the tables (lists of rows, each with its source label),
    in first-seen order."""
    cities = []
    for table, source in tables:
        for name, others, country, lat, lon, certainty, pops in table:
            others = [o for o in others if o.lower() != name.lower()]
            names = {n.lower() for n in [name] + ([] if country == USA else others)}
            city = next((c for c in cities if c.matches(names, lat, lon)), None)
            if city is None:
                city = City(name, others, country, lat, lon, certainty)
                cities.append(city)
            city.names |= names
            for y, p in pops.items():
                city.records.setdefault(y, (p, source))
    return cities


def points(cities):
    out = []
    for c in cities:
        years = sorted(c.records)
        for i, y in enumerate(years):
            nxt = years[i + 1] if i + 1 < len(years) else None
            end = nxt - 1 if nxt is not None and nxt - y <= MAX_GAP else y + HOLD - 1
            if nxt is not None:
                end = min(end, nxt - 1)
            if end == 0:
                end = -1
            end = min(end, LAST_YEAR)
            if y > LAST_YEAR:
                continue
            pop, source = c.records[y]
            when = f"{-y} BCE" if y < 0 else f"{y} CE" if y < 1000 else str(y)
            info = [f"pop. {pop:,} in {when} ({source})"]
            if c.country == USA:
                info.append(", ".join(c.others[:1] + [c.country]))
            else:
                if c.others:
                    info.append("also " + ", ".join(c.others))
                if c.country:
                    info.append(c.country)
            if c.certainty in CERTAINTY:
                info.append(CERTAINTY[c.certainty])
            out.append({"name": c.name, "lat": c.lat, "lon": c.lon, "from": y, "to": end,
                        "category": 0, "size": size_of(pop), "info": " · ".join(info)})
    out.sort(key=lambda p: (p["from"], -p["size"], p["name"]))
    return out


def convert(texts):
    tables = [(rows(t), label) for t, (_, label) in zip(texts, SOURCES)]
    return dated_points.encode(TITLE, 0, CATEGORIES, points(merge(tables)))


def main(argv):
    if len(argv) >= 3:
        paths, out = argv[:3], (argv[3] if len(argv) > 3 else OUT)
    else:
        import data_sources

        paths, out = [data_sources.fetch(name) for name, _ in SOURCES], OUT
    texts = []
    for p in paths:
        with open(p, "rb") as f:
            texts.append(f.read().decode("cp1252"))
    data = convert(texts)
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
